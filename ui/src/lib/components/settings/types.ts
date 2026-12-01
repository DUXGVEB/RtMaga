import type { Settings } from "../../types";

export type SettingsTabKey =
  | "general"
  | "reader"
  | "floating"
  | "accessibility"
  | "network"
  | "storage"
  | "system";

export type StorageSubTab = "source" | "manga" | "hidden";

export type SettingsExpandKey =
  | "accent"
  | "navOrder"
  | "readerBehavior"
  | "floatingPlacement"
  | "supplemental"
  | "feedback"
  | "diagnostics";

export interface SettingsCategoryMeta {
  id: SettingsTabKey;
  label: string;
  summary: string;
}

export interface SettingsSearchEntry {
  id: string;
  tab: SettingsTabKey;
  title: string;
  subtitle: string;
  keywords: string;
  anchorId?: string;
  expandKey?: SettingsExpandKey;
  storageTab?: StorageSubTab;
}

export type SettingsPatchFn = (mutator: (draft: Settings) => void, debounceMs?: number) => void;
