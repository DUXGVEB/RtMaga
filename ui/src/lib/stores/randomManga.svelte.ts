export type RandomMangaScope = "all" | "bookmarks";

class RandomMangaStore {
  isOpen = $state(false);
  scope = $state<RandomMangaScope>("all");
  lastPickedId = $state<number | null>(null);
  recentIds = $state<number[]>([]);

  open(initialScope: RandomMangaScope = "all") {
    this.scope = initialScope;
    this.isOpen = true;
  }

  close() {
    this.isOpen = false;
  }

  rememberPick(id: number) {
    this.lastPickedId = id;
    this.recentIds = [id, ...this.recentIds.filter((item) => item !== id)].slice(0, 6);
  }
}

export const randomMangaStore = new RandomMangaStore();
