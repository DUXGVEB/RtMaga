import { api } from "../api";
import type { DeviceEnvInfo, OrientationLockMode } from "../types";

const DEFAULT_ENV: DeviceEnvInfo = {
  platform: "android",
  sdkInt: 0,
  manufacturer: "",
  model: "",
  skin: "aosp",
  realDeviceName: "Android Device",
  orientation: "portrait",
  orientationLock: "auto",
  viewportWidthDp: 412,
  viewportHeightDp: 915,
  immersive: true,
  insets: {
    cutoutTop: 0,
    cutoutBottom: 0,
    cutoutLeft: 0,
    cutoutRight: 0,
    gestureLeft: 0,
    gestureRight: 0,
    imeBottom: 0,
  },
};

class DeviceEnvStore {
  info = $state<DeviceEnvInfo>(structuredClone(DEFAULT_ENV));
  viewportWidth = $state(typeof window !== "undefined" ? window.innerWidth : 412);
  viewportHeight = $state(typeof window !== "undefined" ? window.innerHeight : 915);
  lastOrientationChangeAt = $state(0);

  isAndroid = $derived(true);
  isMobile = $derived(true);
  isLandscape = $derived(
    this.viewportWidth !== this.viewportHeight
      ? this.viewportWidth > this.viewportHeight
      : this.info.orientation === "landscape"
  );
  layoutTier = $derived<"compact" | "rail">(
    this.viewportWidth < 768 ? "compact" : "rail"
  );

  private initialized = false;

  private syncPlatformDataset() {
    if (typeof document === "undefined") return;
    document.documentElement.dataset.platform = "android";
  }

  async init() {
    if (this.initialized) return;
    this.initialized = true;

    this.syncPlatformDataset();

    const updateViewport = () => {
      const h = Math.round(window.visualViewport?.height ?? window.innerHeight);
      const w = Math.round(window.visualViewport?.width ?? window.innerWidth);
      this.viewportWidth = w > 0 ? w : window.innerWidth;
      this.viewportHeight = h > 0 ? h : window.innerHeight;
      document.documentElement.style.setProperty("--app-height", `${this.viewportHeight}px`);
      document.documentElement.style.setProperty("--app-width", `${this.viewportWidth}px`);
    };
    updateViewport();
    window.addEventListener("resize", updateViewport);
    window.visualViewport?.addEventListener("resize", updateViewport);
    window.addEventListener("orientationchange", () => {
      this.lastOrientationChangeAt = Date.now();
      updateViewport();
      window.setTimeout(updateViewport, 160);
      window.setTimeout(updateViewport, 360);
    });

    window.addEventListener("rtmaga:env-changed", (e) => {
      const detail = (e as CustomEvent<Partial<DeviceEnvInfo>>).detail;
      if (detail) {
        this.info = {
          ...this.info,
          ...detail,
          platform: "android",
          insets: {
            ...this.info.insets,
            ...(detail.insets ?? {}),
          },
        };
        this.syncPlatformDataset();
      }
      updateViewport();
    });

    window.addEventListener("rtmaga:orientation-changed", (e) => {
      const detail = (e as CustomEvent<{ orientation?: string; width?: number; height?: number }>).detail;
      this.lastOrientationChangeAt = Date.now();
      if (detail?.orientation) {
        this.info = { ...this.info, orientation: detail.orientation };
      }
      updateViewport();
      // Re-assert viewport metrics after HyperOS/MIUI layout settles.
      window.setTimeout(updateViewport, 150);
      window.setTimeout(updateViewport, 360);
    });

    try {
      const env = await api.getDeviceEnv();
      this.info = {
        ...DEFAULT_ENV,
        ...env,
        platform: "android",
        insets: {
          ...DEFAULT_ENV.insets,
          ...(env.insets ?? {}),
        },
      };
      this.syncPlatformDataset();
      void api.setImmersive(true).catch(() => {});
    } catch {
      this.syncPlatformDataset();
    }
  }

  async setOrientationLock(mode: OrientationLockMode): Promise<boolean> {
    this.info = { ...this.info, orientationLock: mode };
    try {
      const res = await api.setOrientationLock(mode);
      return res.ok;
    } catch {
      return false;
    }
  }

  async reassertImmersive() {
    try {
      await api.setImmersive(true);
    } catch {
      // Ignore outside Android runtime.
    }
  }
}

export const deviceEnv = new DeviceEnvStore();
