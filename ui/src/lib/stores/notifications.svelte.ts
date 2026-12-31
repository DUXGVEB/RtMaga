import { api } from "../api";
import type { NotificationItemView } from "../types";
import { coverCache } from "./coverCache.svelte";

class NotificationsStore {
  items = $state<NotificationItemView[]>([]);
  drawerOpen = $state(false);
  loading = $state(false);

  unreadCount = $derived(this.items.filter((n) => !n.read).length);

  private initialized = false;

  async init() {
    if (this.initialized) return;
    this.initialized = true;
    await this.refresh();
    try {
      await api.onNotificationsUpdated(() => {
        void this.refresh();
      });
    } catch {
    }
  }

  async refresh() {
    this.loading = true;
    try {
      const next = await api.listNotifications();
      this.items = next;
      coverCache.prefetchTokens(
        next.map((item) => ({ id: item.mangaId, token: item.coverToken }))
      );
    } catch {
    } finally {
      this.loading = false;
    }
  }

  openDrawer() {
    this.drawerOpen = true;
    void this.refresh();
  }

  closeDrawer() {
    this.drawerOpen = false;
  }

  toggleDrawer() {
    if (this.drawerOpen) {
      this.closeDrawer();
    } else {
      this.openDrawer();
    }
  }

  async markRead(id: number) {
    this.items = this.items.map((item) => (item.id === id ? { ...item, read: true } : item));
    try {
      await api.markNotificationRead(id);
    } catch {
    }
  }

  async markAllRead() {
    this.items = this.items.map((item) => ({ ...item, read: true }));
    try {
      await api.markAllNotificationsRead();
    } catch {
    }
  }

  async remove(id: number) {
    this.items = this.items.filter((item) => item.id !== id);
    try {
      await api.deleteNotification(id);
    } catch {
    }
  }

  async clearAll() {
    this.items = [];
    try {
      await api.clearNotifications();
    } catch {
    }
  }
}

export const notificationsStore = new NotificationsStore();
