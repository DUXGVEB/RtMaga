<script lang="ts">
  import type { FlexCardData, FlexCardHotspot, FlexCardMode, FlexCardVisibility } from "./types";

  interface Props {
    data: FlexCardData;
    mode?: FlexCardMode;
    qrSvg?: string;
    interactive?: boolean;
    activeSpot?: FlexCardHotspot | null;
    visibility?: Partial<FlexCardVisibility>;
    onSpotClick?: (spot: FlexCardHotspot) => void;
    onQrClick?: () => void;
  }

  let {
    data,
    mode = "light",
    qrSvg = "",
    interactive = false,
    activeSpot = null,
    visibility = {},
    onSpotClick,
    onQrClick,
  }: Props = $props();

  const showCover = $derived(visibility.cover !== false);
  const showGenre = $derived(visibility.genre !== false);
  const showTags = $derived(visibility.tags !== false);
  const showDesc = $derived(visibility.desc !== false);
  const showStats = $derived(visibility.stats !== false);
  const showQr = $derived(visibility.qr !== false);
  const showProgress = $derived(visibility.progress !== false);

  const initials = $derived(
    (data.title.match(/\p{L}+/gu) ?? ["T"])
      .slice(0, 2)
      .map((w) => w[0].toUpperCase())
      .join("")
  );
  const progress = $derived(Math.min(100, Math.max(0, data.progress ?? 0)));
  const effectiveCover = $derived(showCover ? data.cover : undefined);
  const normalizedTags = $derived.by(() => {
    const out: string[] = [];
    const seen = new Set<string>();
    for (const raw of data.tags) {
      for (const part of raw.split(/[,;、，；|]/)) {
        const clean = part.trim();
        if (!clean) continue;
        const low = clean.toLowerCase();
        if (seen.has(low)) continue;
        seen.add(low);
        out.push(clean);
      }
    }
    return out;
  });
  const displayGenre = $derived(
    data.genre.split(/[,;、，；|]/)[0]?.trim() || normalizedTags[0] || "Manga"
  );
  const shownTags = $derived(normalizedTags.slice(0, 3));
  const moreCount = $derived(Math.max(0, normalizedTags.length - 3));
  const displayUrl = $derived(data.url.replace(/^https?:\/\//, ""));

  function hit(spot: FlexCardHotspot, e?: Event) {
    if (!interactive || !onSpotClick) return;
    e?.stopPropagation();
    onSpotClick(spot);
  }

  function handleQrPress(e: Event) {
    e.stopPropagation();
    if (onQrClick) {
      onQrClick();
      return;
    }
    hit("foot", e);
  }
</script><article class="fc {mode}" class:has={!!effectiveCover}>
  <div class="bg">
    {#if effectiveCover}
      <img src={effectiveCover} alt="" decoding="sync" draggable="false" class="bg-img" />
    {/if}
  </div>

  <div
    class="cover"
    class:spot={interactive}
    class:spot-active={interactive && activeSpot === "cover"}
    role={interactive ? "button" : undefined}
    tabindex={interactive ? 0 : undefined}
    onclick={(e) => hit("cover", e)}
    onkeydown={(e) => {
      if (interactive && (e.key === "Enter" || e.key === " ")) hit("cover", e);
    }}
  >
    {#if effectiveCover}
      <img src={effectiveCover} alt="" decoding="sync" draggable="false" class="cover-img" />
    {/if}
    {#if showGenre}
      <span
        class="pill"
        class:spot={interactive}
        class:spot-active={interactive && activeSpot === "genre"}
        role={interactive ? "button" : undefined}
        tabindex={interactive ? 0 : undefined}
        onclick={(e) => hit("genre", e)}
        onkeydown={(e) => {
          if (interactive && (e.key === "Enter" || e.key === " ")) hit("genre", e);
        }}
      >
        {displayGenre}
      </span>
    {/if}
    <span class="ini">{initials}</span>
  </div>

  <div class="panel">
    <div class="top">
      <div
        class="meta"
        class:spot={interactive}
        class:spot-active={interactive && activeSpot === "meta"}
        role={interactive ? "button" : undefined}
        tabindex={interactive ? 0 : undefined}
        onclick={(e) => hit("meta", e)}
        onkeydown={(e) => {
          if (interactive && (e.key === "Enter" || e.key === " ")) hit("meta", e);
        }}
      >
        <span>{data.source}</span><span>{data.status}</span>
      </div>
      <h1
        class="title"
        class:spot={interactive}
        class:spot-active={interactive && activeSpot === "title"}
        role={interactive ? "button" : undefined}
        tabindex={interactive ? 0 : undefined}
        onclick={(e) => hit("title", e)}
        onkeydown={(e) => {
          if (interactive && (e.key === "Enter" || e.key === " ")) hit("title", e);
        }}
      >
        {data.title}
      </h1>
      <p
        class="author"
        class:spot={interactive}
        class:spot-active={interactive && activeSpot === "author"}
        role={interactive ? "button" : undefined}
        tabindex={interactive ? 0 : undefined}
        onclick={(e) => hit("author", e)}
        onkeydown={(e) => {
          if (interactive && (e.key === "Enter" || e.key === " ")) hit("author", e);
        }}
      >
        Tác giả <b>{data.author}</b>
      </p>
      {#if showTags}
        <div
          class="tags"
          class:spot={interactive}
          class:spot-active={interactive && activeSpot === "tags"}
          role={interactive ? "button" : undefined}
          tabindex={interactive ? 0 : undefined}
          onclick={(e) => hit("tags", e)}
          onkeydown={(e) => {
            if (interactive && (e.key === "Enter" || e.key === " ")) hit("tags", e);
          }}
        >
          {#each shownTags as tag (tag)}<span class="tag">{tag}</span>{/each}
          {#if moreCount > 0}<span class="tag more">+{moreCount}</span>{/if}
        </div>
      {/if}
    </div>

    <div class="bottom">
      {#if showDesc}
        <p
          class="desc"
          class:spot={interactive}
          class:spot-active={interactive && activeSpot === "desc"}
          role={interactive ? "button" : undefined}
          tabindex={interactive ? 0 : undefined}
          onclick={(e) => hit("desc", e)}
          onkeydown={(e) => {
            if (interactive && (e.key === "Enter" || e.key === " ")) hit("desc", e);
          }}
        >
          {data.description || " "}
        </p>
      {/if}
      {#if showStats}
        <div
          class="stats"
          class:spot={interactive}
          class:spot-active={interactive && activeSpot === "stats"}
          role={interactive ? "button" : undefined}
          tabindex={interactive ? 0 : undefined}
          onclick={(e) => hit("stats", e)}
          onkeydown={(e) => {
            if (interactive && (e.key === "Enter" || e.key === " ")) hit("stats", e);
          }}
        >
          <div><b>{data.chapters}</b><span>Chương</span></div>
          <div class="stat-rating"><b>{data.rating}</b><span>Đánh giá</span></div>
          <div><b>{data.views}</b><span>Lượt đọc</span></div>
        </div>
      {/if}
      <div
        class="foot"
        class:spot={interactive}
        class:spot-active={interactive && activeSpot === "foot"}
        role={interactive ? "button" : undefined}
        tabindex={interactive ? 0 : undefined}
        onclick={(e) => hit("foot", e)}
        onkeydown={(e) => {
          if (interactive && (e.key === "Enter" || e.key === " ")) hit("foot", e);
        }}
      >
        {#if showQr}
          <button
            type="button"
            class="qr"
            aria-label="QR"
            onclick={handleQrPress}
          >
            {@html qrSvg}
          </button>
        {/if}
        <div class="link"><b>Quét để đọc</b><span>{displayUrl}</span></div>
        <span class="btn">Đọc ngay →</span>
      </div>
    </div>

    {#if showProgress}
      <div
        class="prog"
        class:spot={interactive}
        class:spot-active={interactive && activeSpot === "progress"}
        role={interactive ? "button" : undefined}
        tabindex={interactive ? 0 : undefined}
        onclick={(e) => hit("progress", e)}
        onkeydown={(e) => {
          if (interactive && (e.key === "Enter" || e.key === " ")) hit("progress", e);
        }}
      >
        <i style="width: {progress}%;"></i>
      </div>
    {/if}
  </div>
</article>
<style>
  .fc {
    container-type: inline-size;
    width: 100%;
    max-width: 520px;
    aspect-ratio: 4 / 3;
    position: relative;
    display: flex;
    overflow: hidden;
    isolation: isolate;
    border-radius: 22px;
    font-family: system-ui, -apple-system, "Helvetica Neue", sans-serif;
    box-shadow: 0 14px 34px -14px rgb(0 0 0 / 0.6), 0 0 0 0.5px rgb(255 255 255 / 0.14);
  }
  .light {
    --fg: #111;
    --mute: rgb(60 60 67 / 0.62);
    --glass: rgb(255 255 255 / 0.58);
    --sep: rgb(0 0 0 / 0.12);
    --chip: rgb(0 0 0 / 0.07);
    --btnbg: #111;
    --btnfg: #fff;
    --cbg: #121214;
    --dot: #2c2c30;
    --ini: #fff;
    --pillbg: #fff;
    --pillfg: #111;
    --b1: #fff;
    --b2: #c4c4cc;
    --b3: #e4e4e8;
  }
  .dark {
    --fg: #fff;
    --mute: rgb(235 235 245 / 0.62);
    --glass: rgb(18 18 20 / 0.55);
    --sep: rgb(255 255 255 / 0.16);
    --chip: rgb(255 255 255 / 0.12);
    --btnbg: #fff;
    --btnfg: #111;
    --cbg: #f1f1f3;
    --dot: #d2d2d8;
    --ini: #111;
    --pillbg: #111;
    --pillfg: #fff;
    --b1: #47474e;
    --b2: #16161a;
    --b3: #0c0c0e;
  }

  .bg {
    position: absolute;
    inset: -5cqw;
    z-index: -1;
    overflow: hidden;
    transform: translateZ(0);
    background:
      radial-gradient(60% 60% at 22% 20%, var(--b1), transparent),
      radial-gradient(55% 55% at 85% 80%, var(--b2), transparent),
      var(--b3);
    filter: blur(22px) saturate(1.2);
  }
  .bg-img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    pointer-events: none;
    user-select: none;
  }

  .cover {
    flex: none;
    width: 38cqw;
    position: relative;
    overflow: hidden;
    background:
      radial-gradient(circle, var(--dot) 27%, transparent 30%) 0 0 / 3.4cqw 3.4cqw,
      var(--cbg);
  }
  .cover-img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    pointer-events: none;
    user-select: none;
  }
  .pill {
    position: absolute;
    z-index: 1;
    top: 3cqw;
    left: 3cqw;
    max-width: 31cqw;
    padding: 0.9cqw 2.4cqw;
    border-radius: 99px;
    background: var(--pillbg);
    color: var(--pillfg);
    font-size: 2.3cqw;
    line-height: 1.2;
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ini {
    position: absolute;
    z-index: 1;
    left: 3.2cqw;
    bottom: 2.2cqw;
    font-size: 18cqw;
    line-height: 1;
    font-weight: 800;
    letter-spacing: -0.06em;
    color: var(--ini);
  }
  .has .ini {
    display: none;
  }

  .panel {
    flex: 1;
    min-width: 0;
    min-height: 0;
    position: relative;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 1.2cqw;
    padding: 3cqw 3.6cqw 3.4cqw;
    color: var(--fg);
    background: var(--glass);
    -webkit-backdrop-filter: blur(30px) saturate(1.5);
    backdrop-filter: blur(30px) saturate(1.5);
    box-shadow: inset 1px 0 0 rgb(255 255 255 / 0.28);
  }
  .top {
    display: flex;
    flex-direction: column;
    gap: 1cqw;
    min-width: 0;
  }
  .meta {
    display: flex;
    justify-content: space-between;
    gap: 1.8cqw;
    font-size: 2.25cqw;
    line-height: 1.2;
    color: var(--mute);
    font-weight: 500;
  }
  .meta span {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .title {
    margin: 0;
    font-size: 3.9cqw;
    line-height: 1.18;
    font-weight: 800;
    letter-spacing: -0.025em;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .author {
    margin: 0;
    font-size: 2.35cqw;
    line-height: 1.2;
    color: var(--mute);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .author b {
    color: var(--fg);
    font-weight: 600;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 0.9cqw;
    max-height: 4.8cqw;
    overflow: hidden;
  }
  .tag {
    font-size: 2.05cqw;
    line-height: 1.2;
    padding: 0.65cqw 1.7cqw;
    border-radius: 99px;
    background: var(--chip);
    white-space: nowrap;
  }
  .tag.more {
    color: var(--mute);
  }

  .bottom {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    gap: 1.4cqw;
    min-width: 0;
  }
  .desc {
    margin: 0;
    font-size: 2.15cqw;
    line-height: 1.32;
    color: var(--mute);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .stats {
    display: grid;
    grid-template-columns: 1fr 0.85fr 1fr;
    padding-top: 1.2cqw;
    border-top: 1px solid var(--sep);
  }
  .stats div {
    min-width: 0;
  }
  .stats div + div {
    padding-left: 1.8cqw;
    border-left: 1px solid var(--sep);
  }
  .stats b {
    display: block;
    font-size: 2.9cqw;
    line-height: 1.1;
    font-weight: 700;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .stats .stat-rating b {
    font-size: 2.55cqw;
  }
  .stats span {
    display: block;
    margin-top: 0.2cqw;
    font-size: 1.85cqw;
    line-height: 1.15;
    color: var(--mute);
  }

  .foot {
    display: flex;
    align-items: center;
    gap: 2cqw;
    min-width: 0;
  }
  .qr {
    flex: none;
    width: 14.5cqw;
    height: 14.5cqw;
    padding: 1.1cqw;
    border: 0;
    border-radius: 1.8cqw;
    background: #fff;
    color: #000;
    cursor: pointer;
    box-shadow: 0 2px 8px rgb(0 0 0 / 0.14);
  }
  .qr :global(svg) {
    display: block;
    width: 100%;
    height: 100%;
  }
  .link {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.3cqw;
  }
  .link b {
    font-size: 2.35cqw;
    line-height: 1.2;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .link span {
    font-size: 1.95cqw;
    line-height: 1.2;
    color: var(--mute);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .btn {
    flex: none;
    padding: 1.5cqw 2.4cqw;
    border-radius: 99px;
    background: var(--btnbg);
    color: var(--btnfg);
    font-size: 2.25cqw;
    line-height: 1.2;
    font-weight: 600;
    white-space: nowrap;
  }

  .prog {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 0.9cqw;
    background: var(--sep);
  }
  .prog i {
    display: block;
    height: 100%;
    background: var(--fg);
  }

  .spot {
    cursor: pointer;
    transition: outline-color 140ms ease;
    outline: 1.5px solid transparent;
    outline-offset: 2px;
    border-radius: 8px;
  }
  .spot-active {
    outline-color: var(--fg);
  }
</style>
