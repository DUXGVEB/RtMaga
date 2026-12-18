/**
 * Formats an internal backend site identifier (e.g. `generic:reader.example.org`, `local:cbz`)
 * into a clean user-facing label without exposing internal prefixes.
 */
export function formatSiteLabel(raw: string | null | undefined): string {
  const trimmed = (raw ?? "").trim();
  if (!trimmed) return "";
  const lower = trimmed.toLowerCase();
  if (lower === "local:cbz") return "Local CBZ";
  if (lower === "local:tachibk") return "Imported Backup";
  if (lower.startsWith("generic:")) {
    return trimmed.slice("generic:".length).trim();
  }
  if (lower.startsWith("adapter:")) {
    return trimmed.slice("adapter:".length).trim();
  }
  if (lower.startsWith("local:")) {
    return trimmed.slice("local:".length).trim();
  }
  return trimmed;
}
