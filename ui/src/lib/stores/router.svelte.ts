import { api } from "../api";
import type { CatalogPageView, SettingsSection } from "../types";
import { notificationsStore } from "./notifications.svelte";
import { randomMangaStore } from "./randomManga.svelte";
import { settingsStore } from "./settings.svelte";
import { toasts } from "./toast.svelte";

export type PreloadedRouteName =
  | "home"
  | "sources"
  | "bookmarks"
  | "history"
  | "settings"
  | "search";

export const PRELOADED_ROUTES: readonly PreloadedRouteName[] = [
  "home",
  "sources",
  "bookmarks",
  "history",
  "settings",
  "search",
];

const PRELOADED_ROUTE_SET: ReadonlySet<string> = new Set<PreloadedRouteName>(PRELOADED_ROUTES);

export function isPreloadedRoute(name: Route["name"]): name is PreloadedRouteName {
  return PRELOADED_ROUTE_SET.has(name);
}

export type NavTransitionDirection = "forward" | "back" | "none";

export type SettingsRouteSection = SettingsSection | "accessibility";

export type SettingsSubTarget = "supplemental" | "feedback" | "hidden";

export type Route =
  | { name: "home" }
  | { name: "sources"; initialQuery?: string }
  | {
      name: "browse";
      url: string;
      sourceId?: number;
      initialCatalog?: CatalogPageView;
      initialTag?: string;
    }
  | { name: "bookmarks" }
  | { name: "manga"; id: number }
  | {
      name: "reader";
      mangaId: number;
      chapterUrl: string;
      scrollRatio?: number;
      pageIndex?: number;
    }
  | { name: "history" }
  | { name: "search" }
  | { name: "settings"; section?: SettingsRouteSection; subTarget?: SettingsSubTarget };

export function hasSettingsSubScreenRoute(route: Route): boolean {
  return route.name === "settings" && Boolean(route.section || route.subTarget);
}

function isTopLevelDestination(route: Route): boolean {
  if (route.name === "settings") {
    return !route.section && !route.subTarget;
  }
  return PRELOADED_ROUTE_SET.has(route.name);
}

type BackInterceptor = () => boolean;

const MAX_STACK_DEPTH = 32;

function routesEqual(a: Route, b: Route): boolean {
  if (a.name !== b.name) return false;
  if (a.name === "sources" && b.name === "sources") return a.initialQuery === b.initialQuery;
  if (a.name === "browse" && b.name === "browse") {
    return a.url === b.url && a.sourceId === b.sourceId && a.initialTag === b.initialTag;
  }
  if (a.name === "manga" && b.name === "manga") return a.id === b.id;
  if (a.name === "reader" && b.name === "reader") {
    return a.mangaId === b.mangaId && a.chapterUrl === b.chapterUrl;
  }
  if (a.name === "settings" && b.name === "settings") {
    return a.section === b.section && a.subTarget === b.subTarget;
  }
  return true;
}

class RouterStore {
  current = $state<Route>({ name: "home" });
  previous = $state<Route | null>(null);
  settingsSubScreenActive = $state(false);
  /** Incremented on route changes and explicit re-taps (except Home re-tap, which uses scrollTopPulse). */
  navPulse = $state(0);
  /** Incremented only on real route transitions so the page-flip stage animates once per change. */
  transitionSeq = $state(0);
  /** Direction of the latest route transition (`forward` = enter from right, `back` = enter from left). */
  transitionDir = $state<NavTransitionDirection>("none");
  /** Incremented when the user taps the already-active primary tab (e.g. Home) to smoothly scroll to top without reloading. */
  scrollTopPulse = $state(0);
  /** Directional horizontal slide hint (`1` = forward from right, `-1` = back from left, `0` = none). */
  lastTabSlideDir = $state<-1 | 0 | 1>(0);
  private stack: Route[] = [];
  private backInterceptors: BackInterceptor[] = [];
  private backBridgeInstalled = false;
  private historyResumeBusy = false;

  installBackBridge() {
    if (this.backBridgeInstalled || typeof window === "undefined") return;
    this.backBridgeInstalled = true;
    (window as unknown as { __rtmagaBackPress?: () => boolean }).__rtmagaBackPress = () =>
      this.handleSystemBackPress();
  }

  /**
   * Registers a LIFO interceptor for modals, drawers, and popovers.
   * Return `true` if the interceptor consumed the Back event.
   */
  registerBackInterceptor(fn: BackInterceptor): () => void {
    this.backInterceptors.push(fn);
    return () => {
      const idx = this.backInterceptors.lastIndexOf(fn);
      if (idx >= 0) this.backInterceptors.splice(idx, 1);
    };
  }

  private dismissOverlays() {
    if (notificationsStore.drawerOpen) {
      notificationsStore.closeDrawer();
    }
    if (randomMangaStore.isOpen) {
      randomMangaStore.close();
    }
  }

  private commitTransition(next: Route, dir: NavTransitionDirection, emitTransition = true) {
    this.previous = this.current;
    this.current = next;
    this.transitionDir = dir;
    this.lastTabSlideDir = dir === "forward" ? 1 : dir === "back" ? -1 : 0;
    this.navPulse += 1;
    if (emitTransition) {
      this.transitionSeq += 1;
    }
  }

  private pushAndSet(next: Route, replace = false) {
    this.dismissOverlays();
    if (routesEqual(this.current, next)) {
      this.transitionDir = "none";
      this.lastTabSlideDir = 0;
      if (PRELOADED_ROUTE_SET.has(next.name)) {
        this.scrollTopPulse += 1;
        if (next.name === "settings") {
          this.navPulse += 1;
        }
        return;
      }
      this.current = next;
      this.navPulse += 1;
      return;
    }

    // Re-tapping Sources with cleared query while already on Sources stays in place.
    if (
      this.current.name === "sources" &&
      next.name === "sources" &&
      !next.initialQuery
    ) {
      this.transitionDir = "none";
      this.lastTabSlideDir = 0;
      this.current = next;
      this.scrollTopPulse += 1;
      return;
    }

    // Same-manga chapter switches inside Reader update props in place without page slide.
    if (
      replace &&
      this.current.name === "reader" &&
      next.name === "reader" &&
      this.current.mangaId === next.mangaId
    ) {
      this.commitTransition(next, "none", false);
      return;
    }

    if (next.name === "home") {
      this.stack = [];
      this.commitTransition(next, "back", true);
      return;
    }

    // Top-level navigation switches collapse stack to [Home] so one Back always returns to Home.
    if (isTopLevelDestination(next)) {
      this.stack = [{ name: "home" }];
      this.commitTransition(next, "forward", true);
      return;
    }

    if (!replace) {
      this.stack.push(this.current);
      if (this.stack.length > MAX_STACK_DEPTH) {
        this.stack.shift();
      }
    }
    this.commitTransition(next, replace ? "none" : "forward", true);
  }

  goHome() {
    this.dismissOverlays();
    if (this.current.name === "home") {
      this.transitionDir = "none";
      this.lastTabSlideDir = 0;
      this.scrollTopPulse += 1;
      return;
    }
    this.stack = [];
    this.commitTransition({ name: "home" }, "back", true);
  }

  goSources(initialQuery?: string) {
    this.pushAndSet({ name: "sources", initialQuery });
  }

  goBrowse(
    url: string,
    initialCatalog?: CatalogPageView,
    replace = false,
    sourceId?: number,
    initialTag?: string
  ) {
    this.pushAndSet({ name: "browse", url, sourceId, initialCatalog, initialTag }, replace);
  }

  goBookmarks() {
    this.pushAndSet({ name: "bookmarks" });
  }

  goManga(id: number) {
    this.pushAndSet({ name: "manga", id });
  }

  goReader(
    mangaId: number,
    chapterUrl: string,
    scrollRatio?: number,
    pageIndex?: number,
    replace = false
  ) {
    const shouldReplace =
      replace || (this.current.name === "reader" && this.current.mangaId === mangaId);
    this.pushAndSet(
      { name: "reader", mangaId, chapterUrl, scrollRatio, pageIndex },
      shouldReplace
    );
  }

  goHistory() {
    this.pushAndSet({ name: "history" });
  }

  goSearch() {
    this.pushAndSet({ name: "search" });
  }

  /**
   * History nav button behavior:
   * - If on another screen -> open History.
   * - If ALREADY on History -> resume the last persisted reading destination cleanly.
   */
  async goHistoryOrResume() {
    this.dismissOverlays();
    if (this.current.name !== "history") {
      this.goHistory();
      return;
    }
    if (this.historyResumeBusy) return;
    this.historyResumeBusy = true;
    try {
      const dest = await api.getLastReadingDestination();
      if (dest) {
        this.goReader(dest.mangaId, dest.chapterUrl, dest.scrollRatio, dest.pageIndex);
        return;
      }
      toasts.push(settingsStore.t.historyNoResumeTarget, "info", 2200);
    } catch {
      toasts.push(settingsStore.t.historyNoResumeTarget, "info", 2200);
    } finally {
      this.historyResumeBusy = false;
    }
  }

  updateCurrentReaderPosition(chapterUrl: string, scrollRatio: number, pageIndex: number) {
    if (this.current.name === "reader") {
      this.current = {
        ...this.current,
        chapterUrl,
        scrollRatio,
        pageIndex,
      };
    }
  }

  goSettings(section?: SettingsRouteSection, subTarget?: SettingsSubTarget) {
    this.pushAndSet({ name: "settings", section, subTarget });
  }

  /**
   * Stamps the active Settings route with an exact section/subTarget before navigating deeper
   * (e.g. opening a hidden manga from Storage -> Hidden so Back returns directly to Hidden).
   */
  stampSettingsLocation(section?: SettingsRouteSection, subTarget?: SettingsSubTarget) {
    if (this.current.name === "settings") {
      this.current = { name: "settings", section, subTarget };
    }
  }

  returnToSettingsRoot() {
    this.dismissOverlays();
    this.settingsSubScreenActive = false;
    if (this.current.name === "settings") {
      this.current = { name: "settings" };
      this.stack = [{ name: "home" }];
    }
  }

  /**
   * Navigates one step back in the in-app navigation stack.
   * When exiting Reader with an empty stack, returns to the corresponding Manga Detail screen.
   * Returns `true` if navigation occurred, or `false` if already at root Home.
   */
  goBack(): boolean {
    this.dismissOverlays();
    if (
      this.current.name === "settings" &&
      (this.settingsSubScreenActive || hasSettingsSubScreenRoute(this.current))
    ) {
      this.settingsSubScreenActive = false;
      this.stack = [{ name: "home" }];
      this.commitTransition({ name: "settings" }, "back", true);
      return true;
    }
    if (this.stack.length > 0) {
      const prev = this.stack.pop()!;
      this.commitTransition(prev, "back", true);
      return true;
    }
    if (this.current.name === "reader") {
      this.commitTransition({ name: "manga", id: this.current.mangaId }, "back", true);
      return true;
    }
    if (this.current.name !== "home") {
      this.commitTransition({ name: "home" }, "back", true);
      return true;
    }
    return false;
  }

  /**
   * Returns the top route on the back stack without popping it.
   */
  peekBack(): Route | null {
    return this.stack.length > 0 ? this.stack[this.stack.length - 1] : null;
  }

  /**
   * Called by Android `MainActivity.kt` OnBackPressedCallback.
   * Dismisses active overlays first, otherwise returns directly to Home and consumes Back on Home.
   */
  handleSystemBackPress(): boolean {
    for (let i = this.backInterceptors.length - 1; i >= 0; i -= 1) {
      try {
        if (this.backInterceptors[i]()) {
          return true;
        }
      } catch {
        // Continue checking remaining interceptors.
      }
    }

    this.goBack();
    return true;
  }
}

export const router = new RouterStore();
