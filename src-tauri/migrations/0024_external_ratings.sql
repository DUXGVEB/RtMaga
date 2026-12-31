-- External metadata ratings (MyAnimeList, AniList, Kitsu, MangaUpdates) stored as
-- JSON: [{"source":"AniList","score":8.6,"url":"https://..."}].
ALTER TABLE manga ADD COLUMN external_ratings_json TEXT;
