<script lang="ts">
  import { Bell, Loader2, X } from "lucide-svelte";
  import { bodyPortal } from "../portal";
  import { pressable } from "../motion";
  import { extractionJobsStore } from "../stores/extractionJobs.svelte";
  import { router } from "../stores/router.svelte";

  let confirmCancelOpen = $state(false);

  const job = $derived(extractionJobsStore.visibleProgressJob);
  const percent = $derived(extractionJobsStore.displayPercent);
  const showPermissionHint = $derived(
    extractionJobsStore.notifPermissionMissing &&
      !extractionJobsStore.notifPermissionHintDismissed
  );

  const progressText = $derived.by(() => {
    if (!job) return "";
    if (job.statusHint && job.state === "paused") {
      return job.statusHint;
    }
    if (job.pagesTotal !== null && job.pagesTotal > 0) {
      return `Saving canvas pages ${job.pagesSaved}/${job.pagesTotal}`;
    }
    return "Scanning";
  });

  $effect(() => {
    const activeJob = job;
    if (!activeJob) {
      confirmCancelOpen = false;
      return;
    }
    const unregister = router.registerBackInterceptor(() => {
      if (confirmCancelOpen) {
        confirmCancelOpen = false;
        return true;
      }
      void extractionJobsStore.finishInBackground(activeJob.jobId);
      return true;
    });
    return unregister;
  });

  function onFinishInBackground() {
    if (!job) return;
    confirmCancelOpen = false;
    void extractionJobsStore.finishInBackground(job.jobId);
  }

  function onConfirmCancel() {
    if (!job) return;
    const id = job.jobId;
    confirmCancelOpen = false;
    void extractionJobsStore.cancelJob(id);
  }
</script>{#if job}
  <div
    use:bodyPortal={{ zIndex: 140 }}
    class="fixed inset-0 z-[140] flex items-center justify-center p-5"
    style="background-color: rgba(8, 10, 16, 0.78); backdrop-filter: blur(12px);"
    role="dialog"
    aria-modal="true"
  >
    <div
      class="card-surface w-full max-w-[380px] rounded-[22px] p-5 shadow-2xl"
      style="background-color: var(--surface-elevated); border: 1px solid var(--divider);"
    >
      <div class="flex items-start justify-between gap-3">
        <div class="min-w-0 flex-1">
          <div class="truncate text-[16px] font-bold" style="color: var(--text);">
            {job.mangaTitle}
          </div>
          <div class="mt-0.5 truncate text-[13px]" style="color: var(--text-muted);">
            {job.chapterName}
          </div>
        </div>
        <Loader2 size={18} class="shrink-0 animate-spin" style="color: var(--primary-fill);" />
      </div>

      <div class="mt-4">
        <div class="flex items-center justify-between text-[13px] font-medium" style="color: var(--text);">
          <span>{progressText}</span>
          {#if percent !== null}
            <span class="tabular-nums">{percent}%</span>
          {/if}
        </div>

        <div
          class="mt-2 h-2.5 w-full overflow-hidden rounded-full"
          style="background-color: var(--surface-inset);"
        >
          {#if percent !== null}
            <div
              class="h-full rounded-full transition-all duration-300"
              style="width: {percent}%; background-color: var(--primary-fill);"
            ></div>
          {:else}
            <div
              class="h-full w-1/2 animate-pulse rounded-full"
              style="background-color: var(--primary-fill);"
            ></div>
          {/if}
        </div>
      </div>

      {#if showPermissionHint}
        <div
          class="mt-4 flex items-center gap-2.5 rounded-[14px] px-3 py-2.5 text-[12px]"
          style="background-color: var(--chip-bg); color: var(--text-muted);"
        >
          <Bell size={15} class="shrink-0" />
          <span class="flex-1">Allow notifications to get alerted when ready.</span>
          <button
            type="button"
            use:pressable
            onclick={() => extractionJobsStore.requestNotificationPermission()}
            class="press-spring rounded-[10px] px-2.5 py-1 text-[11px] font-bold"
            style="background-color: var(--primary-fill); color: var(--primary-fg);"
          >
            Allow
          </button>
          <button
            type="button"
            use:pressable
            onclick={() => extractionJobsStore.dismissPermissionHint()}
            aria-label="Dismiss"
            class="press-spring p-1"
            style="color: var(--text-muted);"
          >
            <X size={13} />
          </button>
        </div>
      {/if}

      {#if confirmCancelOpen}
        <div
          class="mt-4 rounded-[14px] p-3"
          style="background-color: var(--surface-inset); border: 1px solid var(--divider);"
        >
          <p class="text-[13px] font-medium" style="color: var(--text);">
            Cancel saving this chapter?
          </p>
          <div class="mt-3 flex gap-2">
            <button
              type="button"
              use:pressable
              onclick={() => {
                confirmCancelOpen = false;
              }}
              class="press-spring flex-1 rounded-[12px] py-2 text-[13px] font-semibold"
              style="background-color: var(--chip-bg); color: var(--text);"
            >
              Keep saving
            </button>
            <button
              type="button"
              use:pressable
              onclick={onConfirmCancel}
              class="press-spring flex-1 rounded-[12px] py-2 text-[13px] font-semibold"
              style="background-color: var(--red-bg, #b91c1c); color: #ffffff;"
            >
              Confirm cancel
            </button>
          </div>
        </div>
      {:else}
        <div class="mt-5 flex flex-col gap-2">
          <button
            type="button"
            use:pressable
            onclick={onFinishInBackground}
            class="press-spring w-full rounded-[14px] py-2.5 text-[14px] font-bold"
            style="background-color: var(--primary-fill); color: var(--primary-fg);"
          >
            Finish in background
          </button>
          <button
            type="button"
            use:pressable
            onclick={() => {
              confirmCancelOpen = true;
            }}
            class="press-spring w-full rounded-[14px] py-2.5 text-[13px] font-semibold"
            style="background-color: var(--chip-bg); color: var(--red-text);"
          >
            Cancel
          </button>
        </div>
      {/if}
    </div>
  </div>
{/if}
