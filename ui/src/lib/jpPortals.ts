export type JpPortalEngineGroup = "web_magazine" | "comic_portal" | "official_portal";

export interface JpOfficialPortal {
  id: string;
  name: string;
  nativeName: string;
  baseUrl: string;
  engineGroup: JpPortalEngineGroup;
  lang: "ja";
}

/**
 * Static catalog of the 26 built-in official Japanese free manga platforms.
 * Contains generic root domain URLs only — never specific work/series/episode links.
 */
export const JP_OFFICIAL_PORTALS: readonly JpOfficialPortal[] = [
  // Shared Web Magazine portals (11)
  {
    id: "shonenjumpplus",
    name: "Shonen Jump+",
    nativeName: "少年ジャンプ+",
    baseUrl: "https://shonenjumpplus.com",
    engineGroup: "web_magazine",
    lang: "ja",
  },
  {
    id: "tonarinoyj",
    name: "Tonari no Young Jump",
    nativeName: "となりのヤングジャンプ",
    baseUrl: "https://tonarinoyj.jp",
    engineGroup: "web_magazine",
    lang: "ja",
  },
  {
    id: "comic_days",
    name: "Comic DAYS",
    nativeName: "コミックDAYS",
    baseUrl: "https://comic-days.com",
    engineGroup: "web_magazine",
    lang: "ja",
  },
  {
    id: "sunday_webry",
    name: "Sunday Webry",
    nativeName: "サンデーうぇぶり",
    baseUrl: "https://www.sunday-webry.com",
    engineGroup: "web_magazine",
    lang: "ja",
  },
  {
    id: "kuragebunch",
    name: "Kurage Bunch",
    nativeName: "くらげバンチ",
    baseUrl: "https://kuragebunch.com",
    engineGroup: "web_magazine",
    lang: "ja",
  },
  {
    id: "comic_zenon",
    name: "Comic Zenon",
    nativeName: "ゼノン編集部",
    baseUrl: "https://comic-zenon.com",
    engineGroup: "web_magazine",
    lang: "ja",
  },
  {
    id: "comic_gardo",
    name: "Comic Gardo",
    nativeName: "コミックガルド",
    baseUrl: "https://comic-gardo.com",
    engineGroup: "web_magazine",
    lang: "ja",
  },
  {
    id: "comic_earthstar",
    name: "Comic Earth Star",
    nativeName: "コミック アース・スター",
    baseUrl: "https://comic-earthstar.com",
    engineGroup: "web_magazine",
    lang: "ja",
  },
  {
    id: "comic_action",
    name: "Web Action",
    nativeName: "webアクション",
    baseUrl: "https://comic-action.com",
    engineGroup: "web_magazine",
    lang: "ja",
  },
  {
    id: "magcomi",
    name: "MAGCOMI",
    nativeName: "マグコミ",
    baseUrl: "https://magcomi.com",
    engineGroup: "web_magazine",
    lang: "ja",
  },
  {
    id: "ichicomi",
    name: "Ichicomi",
    nativeName: "イチコミ",
    baseUrl: "https://ichicomi.com",
    engineGroup: "web_magazine",
    lang: "ja",
  },
  // Shared Comic Portals (5)
  {
    id: "championcross",
    name: "Champion Cross",
    nativeName: "チャンピオンクロス",
    baseUrl: "https://championcross.jp",
    engineGroup: "comic_portal",
    lang: "ja",
  },
  {
    id: "youngchampion",
    name: "Young Champion Web",
    nativeName: "ヤンチャンWeb",
    baseUrl: "https://youngchampion.jp",
    engineGroup: "comic_portal",
    lang: "ja",
  },
  {
    id: "younganimal",
    name: "Young Animal Web",
    nativeName: "ヤングアニマルWeb",
    baseUrl: "https://younganimal.com",
    engineGroup: "comic_portal",
    lang: "ja",
  },
  {
    id: "takecomic",
    name: "Takecomic",
    nativeName: "竹コミ！",
    baseUrl: "https://takecomic.jp",
    engineGroup: "comic_portal",
    lang: "ja",
  },
  {
    id: "comic_growl",
    name: "Comic Growl",
    nativeName: "コミックグロウル",
    baseUrl: "https://comic-growl.com",
    engineGroup: "comic_portal",
    lang: "ja",
  },
  // Standalone Official Portals (10)
  {
    id: "pixiv_comic",
    name: "pixiv Comic",
    nativeName: "pixivコミック",
    baseUrl: "https://comic.pixiv.net",
    engineGroup: "official_portal",
    lang: "ja",
  },
  {
    id: "comic_walker",
    name: "KadoComi (ComicWalker)",
    nativeName: "カドコミ",
    baseUrl: "https://comic-walker.com",
    engineGroup: "official_portal",
    lang: "ja",
  },
  {
    id: "niconico_manga",
    name: "Niconico Manga",
    nativeName: "ニコニコ漫画",
    baseUrl: "https://manga.nicovideo.jp",
    engineGroup: "official_portal",
    lang: "ja",
  },
  {
    id: "magapoke",
    name: "Magazine Pocket",
    nativeName: "マガポケ",
    baseUrl: "https://pocket.shonenmagazine.com",
    engineGroup: "official_portal",
    lang: "ja",
  },
  {
    id: "gangan_online",
    name: "Gangan Online",
    nativeName: "ガンガンONLINE",
    baseUrl: "https://www.ganganonline.com",
    engineGroup: "official_portal",
    lang: "ja",
  },
  {
    id: "urasunday",
    name: "Ura Sunday",
    nativeName: "裏サンデー",
    baseUrl: "https://urasunday.com",
    engineGroup: "official_portal",
    lang: "ja",
  },
  {
    id: "alphapolis",
    name: "AlphaPolis Official",
    nativeName: "アルファポリス公式漫画",
    baseUrl: "https://www.alphapolis.co.jp/manga/official",
    engineGroup: "official_portal",
    lang: "ja",
  },
  {
    id: "ganma",
    name: "GANMA!",
    nativeName: "ガンマ",
    baseUrl: "https://ganma.jp",
    engineGroup: "official_portal",
    lang: "ja",
  },
  {
    id: "mangaz",
    name: "Manga Library Z",
    nativeName: "マンガ図書館Z",
    baseUrl: "https://www.mangaz.com",
    engineGroup: "official_portal",
    lang: "ja",
  },
  {
    id: "mangaplus",
    name: "MANGA Plus",
    nativeName: "MANGA Plus by SHUEISHA",
    baseUrl: "https://mangaplus.shueisha.co.jp",
    engineGroup: "official_portal",
    lang: "ja",
  },
];

export function filterJpPortals(
  portals: readonly JpOfficialPortal[],
  query: string,
  langFilter: "all" | "ja" = "ja"
): JpOfficialPortal[] {
  const q = query.trim().toLowerCase();
  return portals.filter((p) => {
    if (langFilter !== "all" && p.lang !== langFilter) return false;
    if (!q) return true;
    return (
      p.name.toLowerCase().includes(q) ||
      p.nativeName.toLowerCase().includes(q) ||
      p.baseUrl.toLowerCase().includes(q) ||
      p.id.toLowerCase().includes(q)
    );
  });
}
