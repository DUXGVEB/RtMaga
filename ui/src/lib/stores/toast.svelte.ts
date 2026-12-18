export interface ToastAction {
  label: string;
  onClick: () => void;
}

export interface ToastItem {
  id: number;
  message: string;
  kind: "info" | "success" | "error";
  action?: ToastAction;
}

const MAX_VISIBLE_TOASTS = 2;

class ToastStore {
  items = $state<ToastItem[]>([]);
  private nextId = 1;
  private timers = new Map<number, number>();

  private scheduleDismiss(id: number, durationMs: number) {
    const prev = this.timers.get(id);
    if (prev !== undefined) {
      window.clearTimeout(prev);
    }
    const handle = window.setTimeout(() => {
      this.timers.delete(id);
      this.dismiss(id);
    }, durationMs);
    this.timers.set(id, handle);
  }

  push(
    message: string,
    kind: "info" | "success" | "error" = "info",
    durationMs = 3600,
    action?: ToastAction
  ) {
    const trimmed = message.trim();
    if (!trimmed) return;

    const existing = this.items.find(
      (item) =>
        item.kind === kind &&
        item.message === trimmed &&
        (item.action?.label ?? "") === (action?.label ?? "")
    );
    if (existing) {
      if (action) {
        this.items = this.items.map((item) =>
          item.id === existing.id ? { ...item, action } : item
        );
      }
      this.scheduleDismiss(existing.id, durationMs);
      return;
    }

    const id = this.nextId++;
    let next = [...this.items, { id, message: trimmed, kind, action }];
    while (next.length > MAX_VISIBLE_TOASTS) {
      const removed = next.shift();
      if (removed) {
        const timer = this.timers.get(removed.id);
        if (timer !== undefined) {
          window.clearTimeout(timer);
          this.timers.delete(removed.id);
        }
      }
    }
    this.items = next;
    this.scheduleDismiss(id, durationMs);
  }

  dismiss(id: number) {
    const timer = this.timers.get(id);
    if (timer !== undefined) {
      window.clearTimeout(timer);
      this.timers.delete(id);
    }
    this.items = this.items.filter((t) => t.id !== id);
  }
}

export const toasts = new ToastStore();
