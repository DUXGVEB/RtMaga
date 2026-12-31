import { api } from "./api";

export type ClipboardReadResult =
  | { ok: true; text: string }
  | { ok: false; reason: "empty" | "permission" | "unsupported" };

export async function readClipboardTextSafe(): Promise<ClipboardReadResult> {
  let nativeReadSucceeded = false;
  try {
    const nativeText = await api.readClipboardText();
    nativeReadSucceeded = true;
    const trimmed = nativeText?.trim() ?? "";
    if (trimmed.length > 0) {
      return { ok: true, text: trimmed };
    }
  } catch {
  }

  if (
    typeof navigator !== "undefined" &&
    navigator.clipboard &&
    typeof navigator.clipboard.readText === "function"
  ) {
    try {
      const rawText = (await navigator.clipboard.readText()).trim();
      if (rawText.length > 0) {
        return { ok: true, text: rawText };
      }
      return { ok: false, reason: "empty" };
    } catch (err) {
      if (nativeReadSucceeded) {
        return { ok: false, reason: "empty" };
      }
      const name = err instanceof Error ? err.name : "";
      if (name === "NotAllowedError" || name === "SecurityError") {
        return { ok: false, reason: "permission" };
      }
      return { ok: false, reason: "unsupported" };
    }
  }

  return { ok: false, reason: nativeReadSucceeded ? "empty" : "unsupported" };
}
