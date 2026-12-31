<script lang="ts">
  import {
    Activity,
    AlertTriangle,
    CheckCircle2,
    ChevronDown,
    Loader2,
    RotateCcw,
    Shield,
    XCircle,
    Zap,
  } from "lucide-svelte";
  import { onMount } from "svelte";
  import { api } from "../api";
  import { localizeDohProfileLabel } from "../i18n";
  import { popoverPop, pressable, springSegmentedPill } from "../motion";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import type { DohTestResult, NetworkProviderInfo, NetworkServiceType } from "../types";
  import CollapsiblePanel from "./CollapsiblePanel.svelte";
  import ProxySettingsPanel from "./ProxySettingsPanel.svelte";
  import ToggleSwitch from "./ToggleSwitch.svelte";

  let providers = $state<NetworkProviderInfo[]>([]);
  let testing = $state(false);
  let resetting = $state(false);
  let testResult = $state<DohTestResult | null>(null);
  let showAdvancedProxy = $state(false);

  const s = $derived(settingsStore.value);
  const doh = $derived(s.doh);
  const t = $derived(settingsStore.t);

  const selectedProvider = $derived(
    providers.find((p) => p.id === doh.providerId) ?? providers[0] ?? null
  );
  const missingRequiredAccountId = $derived(
    doh.enabled &&
      Boolean(selectedProvider?.requiresAccountId) &&
      !(doh.customProfileId && doh.customProfileId.trim().length > 0)
  );

  onMount(async () => {
    try {
      providers = await api.getNetworkProviders();
    } catch {
      providers = [];
    }
    if (s.proxy.enabled) {
      showAdvancedProxy = true;
    }
  });

  async function resetNetworkSection() {
    if (resetting) return;
    resetting = true;
    testResult = null;
    try {
      await settingsStore.resetSection("network");
      showAdvancedProxy = false;
    } finally {
      resetting = false;
    }
  }

  function serviceTypeLabel(kind: NetworkServiceType): string {
    if (kind === "dns_filtering") return t.netTypeDnsFiltering;
    if (kind === "local_tunnel") return t.netTypeLocalTunnel;
    return t.netTypeEncryptedDns;
  }

  function selectProvider(provider: NetworkProviderInfo) {
    testResult = null;
    settingsStore.update((d) => {
      d.doh.providerId = provider.id;
      d.doh.profileId = provider.profiles[0]?.id ?? "default";
    });
  }

  function selectProfile(profileId: string) {
    testResult = null;
    settingsStore.update((d) => {
      d.doh.profileId = profileId;
    });
  }

  async function runDohTest() {
    if (testing) return;
    testing = true;
    testResult = null;
    try {
      testResult = await api.testDohProvider($state.snapshot(doh));
    } catch (err) {
      testResult = {
        ok: false,
        latencyMs: 0,
        providerName: selectedProvider?.name ?? doh.providerId,
        profileLabel: doh.profileId,
        resolvedIps: 0,
        error: String(err),
      };
    } finally {
      testing = false;
    }
  }

  function applyLocalWarpSocksPreset() {
    settingsStore.update((d) => {
      d.proxy.enabled = true;
      d.proxy.defaultProxy.protocol = "socks5";
      d.proxy.defaultProxy.host = "127.0.0.1";
      d.proxy.defaultProxy.port = 40000;
      d.proxy.defaultProxy.username = null;
      d.proxy.defaultProxy.password = null;
    });
    showAdvancedProxy = true;
    toasts.push(t.netLocalTunnelPresetApplied, "info", 3200);
  }
</script><section class="net-card card-surface">
  <div class="flex items-center justify-between gap-2">
    <div class="flex min-w-0 items-center gap-2.5">
      <div class="icon-tile">
        <Shield size={16} />
      </div>
      <h2 class="truncate text-sm font-semibold">{t.netProtectionSection}</h2>
    </div>

    <button
      type="button"
      use:pressable
      onclick={resetNetworkSection}
      disabled={resetting}
      class="net-reset-btn press-spring shrink-0"
      title={t.resetSectionBtn}
      aria-label={t.resetSectionBtn}
    >
      <RotateCcw size={13} />
    </button>
  </div>

  <div
    use:springSegmentedPill={doh.enabled}
    class="inset-field grid grid-cols-2 overflow-hidden rounded-[12px] p-1"
    role="radiogroup"
    aria-label={t.netProtectionSection}
  >
    <button
      type="button"
      role="radio"
      aria-checked={!doh.enabled}
      use:pressable
      onclick={() => {
        testResult = null;
        settingsStore.update((d) => (d.doh.enabled = false));
      }}
      class="seg-btn press-spring min-w-0 truncate"
      class:seg-btn-active={!doh.enabled}
    >
      <span class="truncate">{t.netSystemDns}</span>
    </button>
    <button
      type="button"
      role="radio"
      aria-checked={doh.enabled}
      use:pressable
      onclick={() => {
        testResult = null;
        settingsStore.update((d) => (d.doh.enabled = true));
      }}
      class="seg-btn press-spring min-w-0 truncate"
      class:seg-btn-active={doh.enabled}
    >
      <span class="truncate">{t.netEncryptedDnsOn}</span>
    </button>
  </div>

  <CollapsiblePanel open={doh.enabled}>
    <div class="flex flex-col gap-3">

      <div class="flex flex-col gap-2">
        <div class="text-xs font-medium">{t.netSelectProvider}</div>
        <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
          {#each providers as provider (provider.id)}
            {@const active = doh.providerId === provider.id}
            <button
              type="button"
              use:pressable
              onclick={() => selectProvider(provider)}
              class="press-spring flex flex-col gap-1 rounded-[14px] border p-3 text-left"
              style={active
                ? "border-color: var(--primary-fill); background-color: var(--primary-fill); color: var(--primary-fg);"
                : "border-color: var(--border); background-color: var(--surface-inset); color: var(--text);"}
            >
              <div class="flex min-w-0 items-center justify-between gap-2">
                <span class="min-w-0 truncate text-[12.5px] font-bold">{provider.name}</span>
                <span
                  class="shrink-0 whitespace-nowrap rounded-full px-2 py-0.5 text-[10px] font-semibold"
                  style={active
                    ? "background-color: rgba(128, 128, 128, 0.22); color: var(--primary-fg);"
                    : "background-color: var(--chip-bg); color: var(--text-muted);"}
                >
                  {serviceTypeLabel(provider.serviceType)}
                </span>
              </div>
            </button>
          {/each}
        </div>
      </div>

      {#if selectedProvider}
        <div
          class="flex flex-col gap-3 rounded-xl border p-3.5"
          style="background-color: var(--surface-subtle); border-color: var(--border);"
        >
          <div class="flex flex-col gap-1.5">
            <div class="text-xs font-medium">{t.netProfileLabel}</div>
            <div class="flex flex-wrap gap-1.5">
              {#each selectedProvider.profiles as profile (profile.id)}
                <button
                  type="button"
                  use:pressable
                  onclick={() => selectProfile(profile.id)}
                  class="net-pill press-spring whitespace-nowrap"
                  class:net-pill-active={doh.profileId === profile.id}
                  title={settingsStore.value.language === "en" ? profile.description : localizeDohProfileLabel(selectedProvider.id, profile.id, profile.label, t)}
                >
                  {localizeDohProfileLabel(selectedProvider.id, profile.id, profile.label, t)}
                </button>
              {/each}
            </div>
          </div>

          <CollapsiblePanel open={selectedProvider.requiresAccountId}>
            <div class="flex flex-col gap-1">
              <label class="text-xs font-medium" for="doh-account-id">
                {selectedProvider.id === "nextdns"
                  ? t.netNextDnsProfileIdLabel
                  : t.netAccountIdLabel}
              </label>
              <input
                id="doh-account-id"
                type="text"
                value={doh.customProfileId ?? ""}
                oninput={(e) => {
                  const val = e.currentTarget.value.trim();
                  settingsStore.update((d) => {
                    d.doh.customProfileId = val || null;
                  }, 250);
                }}
                placeholder={t.netAccountIdPlaceholder}
                class="rounded-lg border px-3 py-1.5 text-xs outline-none"
                style="background-color: var(--surface); border-color: var(--border); color: var(--text);"
              />
              {#if missingRequiredAccountId}
                <div
                  class="mt-1 flex items-center gap-1.5 text-[11px] font-medium"
                  style="color: var(--red-text);"
                >
                  <AlertTriangle size={12} class="shrink-0" />
                  <span>{t.netMissingAccountIdWarn}</span>
                </div>
              {/if}
            </div>
          </CollapsiblePanel>

          <div class="flex items-center justify-between gap-2 text-xs">
            <div class="font-medium">{t.netSystemFallbackLabel}</div>
            <ToggleSwitch
              size="sm"
              checked={doh.allowSystemFallback}
              ariaLabel={t.netSystemFallbackLabel}
              onchange={(checked) => {
                settingsStore.update((d) => (d.doh.allowSystemFallback = checked));
              }}
            />
          </div>

          <div class="flex flex-wrap items-center justify-between gap-2 pt-1">
            <button
              type="button"
              use:pressable
              onclick={runDohTest}
              disabled={testing || missingRequiredAccountId}
              class="btn-secondary press-spring h-9 rounded-[10px] px-3 text-[12px] disabled:opacity-45"
            >
              {#if testing}
                <Loader2 size={13} class="animate-spin" />
                <span>{t.proxyTesting}</span>
              {:else}
                <Activity size={13} />
                <span>{t.netTestDnsBtn}</span>
              {/if}
            </button>

            {#if testResult}
              <div
                transition:popoverPop|local={{ duration: 150, y: 4 }}
                class="inline-flex items-center gap-1.5 text-[12px] font-semibold"
                style="color: {testResult.ok ? 'var(--text)' : 'var(--red-text)'};"
              >
                {#if testResult.ok}
                  <CheckCircle2 size={14} />
                  <span>{t.netTestDnsOk(testResult.latencyMs, testResult.resolvedIps)}</span>
                {:else}
                  <XCircle size={14} />
                  <span>{testResult.error ?? t.netTestDnsFailed}</span>
                {/if}
              </div>
            {/if}
          </div>
        </div>
      {/if}
    </div>
  </CollapsiblePanel>

  <div
    class="flex flex-col gap-2.5 border-t pt-3"
    style="border-color: var(--border);"
  >
    <button
      type="button"
      use:pressable
      onclick={applyLocalWarpSocksPreset}
      class="press-spring inline-flex w-fit max-w-full min-w-0 items-center gap-1.5 rounded-lg border px-3 py-1.5 text-left text-xs font-medium"
      style="background-color: var(--surface-subtle); border-color: var(--border);"
      title={t.netLocalTunnelPresetDesc}
    >
      <Zap size={13} class="shrink-0" style="color: var(--accent);" />
      <span class="min-w-0 break-words leading-snug">{t.netLocalTunnelPresetBtn}</span>
    </button>

    <button
      type="button"
      use:pressable
      onclick={() => {
        showAdvancedProxy = !showAdvancedProxy;
      }}
      aria-expanded={showAdvancedProxy}
      class="press-spring flex w-full min-w-0 items-center justify-between gap-2 py-0.5 text-left text-xs font-medium"
      style="color: var(--text-muted);"
    >
      <span class="min-w-0 flex-1 leading-snug">{t.netAdvancedProxyToggle}</span>
      <ChevronDown size={14} class="chevron-rot shrink-0" data-open={showAdvancedProxy ? "true" : "false"} />
    </button>
  </div>
</section>

<CollapsiblePanel open={showAdvancedProxy}>
  <ProxySettingsPanel />
</CollapsiblePanel>
<style>
  .net-card {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    min-width: 0;
    overflow-x: clip;
  }

  .seg-btn {
    display: inline-flex;
    min-height: 34px;
    align-items: center;
    justify-content: center;
    padding: 4px 10px;
    border: none;
    border-radius: 9px;
    background: transparent;
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .seg-btn-active {
    color: var(--primary-fg);
  }

  .net-pill {
    padding: 6px 12px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background-color: var(--surface-inset);
    color: var(--text);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .net-pill-active {
    border-color: var(--primary-fill);
    background-color: var(--primary-fill);
    color: var(--primary-fg);
  }

  .net-reset-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 34px;
    height: 34px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background-color: var(--chip-bg);
    color: var(--text);
    cursor: pointer;
  }

  .net-reset-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
