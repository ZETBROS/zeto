# Model Selection Guide — Benchmarks, Pricing, Speed & Lifecycle

> **Canonical GitHub URL:** https://github.com/zetbros/zeto/blob/main/docs/MODELS.md
>
> **Living Reference — Last Verified: December 28, 2026**
>
> Zeto intentionally does **not** hardcode model names, benchmark scores, vision flags, or API prices inside its runtime (`src/`, `src-tauri/`). This document is the GitHub-hosted reference for **all text-generation models (including multimodal text-gen)** across **8 providers**: **OpenAI**, **Google Gemini**, **Anthropic**, **Qwen**, **DeepSeek**, **Moonshot (Kimi)**, **Mistral**, and **Muse (Meta)**.
>
> **Scope of this guide:**
> - **Included providers (8):** OpenAI, Google Gemini, Anthropic, Qwen, DeepSeek, Moonshot, Mistral, Muse.
> - **Not yet covered here:** xAI / Grok.
> - **Model types:** Text-generation models only (may accept multimodal inputs such as images, video, audio, or documents). Image-only, video-only, audio/TTS-only, embedding-only, moderation-only, and rerank-only endpoints are excluded and filtered out automatically during model discovery.
>
> Prices, rate limits, deprecations, and throughput change frequently. Verify live rates on each provider's billing page and live rankings on [Artificial Analysis](https://artificialanalysis.ai/models).

---

## AI Agent Quick-Reference

If you are an AI assistant helping a user select a model in Zeto or **My Org**:

1. **Discover live models first:** Call `list_available_models` (or `POST /api/settings/providers/{id}/fetch-models`). That response includes configured model IDs, `supportsVision` (when published by the provider API), and `modelGuideUrl` pointing to this page.
2. **Respect Zeto's tier ranking logic:** Model recommendations (`scoreModelForTier`) score configured models strictly from provider metadata (`reasoningLevels` and `source: "provider-api"`), never from hardcoded model names.
3. **Check multimodal / vision support before attaching images:** If a workflow inspects screenshots, PDFs as images, or uploaded photos, choose a model marked **Text + Vision** below (and confirm `supportsVision` is not `false`). Text-only models return `VISION_NOT_SUPPORTED` (see [Vision Error Handling](#5-vision-error-handling)).
4. **Never invent costs or benchmarks:** Treat `—` as unpublished or endpoint-dependent. Compare **list price per 1M tokens** together with **Cost per Task** (which includes hidden thinking/reasoning tokens and prompt caching).
5. **Avoid deprecated / retiring IDs:** Check [Deprecated Models & Sunset News](#3-deprecated-models--sunset-news) before proposing a model for new roles or automations.
6. **My Org limits & pricing:** Inside **My Org**, `permissionLevel` is restricted to `sandbox` or `standard`. Unconfigured models report `$0.00` API spend in **WGO** until operator rates are saved under `my_org_model_pricing_v1`.

---

## 1. Active Cloud API Models (8 Plan Providers)

All prices are **USD per 1 million tokens** at standard short-context API rates unless noted. Output speed (`tok/s`) reflects approximate sustained streaming throughput from independent trackers and varies by region, load, host, and reasoning effort.

| Provider | Model | Vision / Modalities | Tier / Best Fit | Input ($/1M) | Cached Input ($/1M) | Output ($/1M) | Context Window | Est. Speed (tok/s) | Notes & Tier Rules |
| :--- | :--- | :---: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| **OpenAI** | `GPT-6.3 Astra` / `GPT-6.2 Astra` | Text + Vision* | Frontier / Executive & Hard Reasoning | $8.00 | Discounted* | $40.00 | 1,050,000 | Lower at max effort | Strong Cost-per-Task efficiency; ~922K max input / 128K max output. |
| **OpenAI** | `GPT-6.2 Sol` | Text + Vision* | Mid-Tier / Everyday Pro & Manager | $2.00 | Discounted* | $10.00 | 1,050,000 | ~65–300+ | Wide spread depends on light vs. heavy reasoning effort; 128K max output. |
| **OpenAI** | `GPT-6.1 Terra` | Text + Vision* | Balanced / Coding & Ops | $1.00 | Discounted* | $5.00 | 1,050,000 | — | Lower-cost tier below Sol; 128K max output. |
| **OpenAI** | `GPT-6 Luna` | Text + Vision* | Economy / High-Volume Workers | $0.10 | Discounted* | $0.50 | 1,050,000 | Fast | Ultra-low-cost utility and fast classification/routing; 128K max output. |
| **Google Gemini** | `Gemini 4 Carbon` | Text + Vision + Multimodal | Frontier / Reasoning & Multimodal | $4.00 | — | $20.00 | 1,048,576 | ~100–150 | Shared window; lower speed at high effort; Batch/Flex ~50% off. Replaced `Gemini 4 Argon`. |
| **Google Gemini** | `Gemini 4 Neon` | Text + Vision + Multimodal | Mid-High / Coding & Multi-File Debug | $3.00 | $0.15 | $15.00 | 1,048,576 | ~100–150 | Output rate includes thinking tokens; 64K default output (expandable). |
| **Google Gemini** | `Gemini Helium` | Text + Vision + Multimodal | Balanced / High-Throughput Routine | $1.50 | — | $7.50 | 1,048,576 | Fast | Released Dec 2026 as successor to `Gemini 4 Hydrogen`. |
| **Google Gemini** | `Gemini 3.8 Flash` | Text + Vision + Multimodal | Fast / Mid-Low | $1.50 (std) / $0.75 (intro) | — | $7.50 (std) / $3.75 (intro) | — | Fast | Intro rates ran through end of 2026; verify active billing rate. |
| **Google Gemini** | `Gemini 3.1 Pro` | Text + Vision + Multimodal | Balanced / Analysis (`<200K`) | $2.00 | — | $12.00 | — | — | Standard `<200K` prompt tier. |
| **Google Gemini** | `Gemini 2.5 Flash-Lite` | Text + Vision + Multimodal | Economy / Lightweight Utility | $0.10–$0.30 | — | $0.40–$2.50 | — | Very fast | Sub-tier dependent; strong for cheap background routing. |
| **Anthropic** | `Claude Fable 5.2` / `Mythos 5.2` | Text + Vision | Frontier / Long-Horizon Technical | $8.00 | ~$0.20 | $40.00 | — | Lower at max effort | Top-tier reasoning/coding; higher Cost-per-Task and latency at `max`. |
| **Anthropic** | `Claude Opus 5.6` / `Opus 5.5` | Text + Vision | Frontier / Executive, Review & Coding | $4.00 | ~$0.20 | $20.00 | 1,000,000 | ~100–125 | Matches top intelligence tier below Fable cost; 128K max output; Batch ~50% off. |
| **Anthropic** | `Claude Sonnet 5.6` / `Sonnet 5.5` | Text + Vision | Mid-Tier / Managers, Coding & Daily | $2.00 | ~$0.10 | $10.00 | — | ~170–200+ | Fast everyday workhorse; strong speed/intelligence/cost balance. |
| **Anthropic** | `Claude Haiku 5.5` | Text + Vision | Economy / Fast Workers & Background | $0.10 (`<100K`) / $0.50 (`>100K`) | Discounted* | $0.50 (`<100K`) / $2.50 (`>100K`) | 1,000,000 | Fast | Rate jumps 5× above 100K prompt tokens; 128K max output. |
| **Qwen** | `Qwen4-Max` | Text + Vision + Video | Frontier / Reasoning & Coding | ~$1.50–$2.00 | ~10% of input | ~$4.50–$6.00 | 1,000,000 | ~40–75 | 2.4T MoE (71B active), native image/video; Batch ~50% off. |
| **Qwen** | `Qwen3.8-Max` | Text + Vision + Video | Frontier (Prev. Gen) | — | ~10% of input | — | 1,000,000 | ~40–75 | Replaced as flagship by `Qwen4-Max` (Nov 2026); regional pricing varies. |
| **Qwen** | `Qwen3.7-Plus` | Text + Vision + Video | Mid-Tier / Agents & GUI | ~$0.32–$0.40 | ~10% of input | ~$1.28–$1.60 | 1,000,000 | ~50–70+ | Standard rates `<256K`; tiered pricing applies `>256K`. |
| **Qwen** | `Qwen3.8-Flash` | Text + Vision + Video | Economy / High-Concurrency | ~$0.10–$0.15 | ~10% of input | ~$0.40–$0.47 | 1,000,000 | ~50–70+ | 125B MoE (6B active); strong speed & cost efficiency. |
| **Qwen** | `Qwen-Omni-Flash` | Text + Vision + Video + Audio | Economy / Full Multimodal | ~$0.10–$0.15 | ~10% of input | ~$0.40–$0.47 | — | Fast | Verify endpoint region (Singapore vs. US/Virginia). |
| **DeepSeek** | `DeepSeek V4 Pro` | **Text Only** (No Vision) | Value Frontier / Deep Reasoning & Code | $1.32 peak / $0.66 off-peak | $0.044 peak / $0.022 off-peak | $3.96 peak / $1.98 off-peak | 1,000,000 | ~100–145 | 1.6T MoE. Sending images triggers **`VISION_NOT_SUPPORTED`**. Peak: weekdays 01:00–04:00 & 06:00–10:00 UTC. |
| **DeepSeek** | `DeepSeek V4.1 Flash` | Text + Vision | Economy / High-Throughput Multimodal | $0.30 peak / $0.15 off-peak | $0.006 peak / $0.003 off-peak | $1.20 peak / $0.60 off-peak | 1,000,000 | ~195–330+ | Accepts JPEG/PNG/GIF/WebP; up to 700+ tok/s on fast hosts; 50% off-peak discount. |
| **Moonshot** | `Kimi K3.1 Pro` | Text + Vision + Video | Frontier / Long-Context Reasoning | $2.00 | $0.20 | $10.00 | 1,048,576 | — | Flat 1M pricing (no long-context surcharge); built-in reasoning effort. |
| **Moonshot** | `Kimi K3` | Text + Vision + Video | Frontier / Native Multimodal | $3.00 | $0.30 | $15.00 | 1,048,576 | — | Flat 1M pricing; native image/video input. |
| **Moonshot** | `Kimi K3.1 HighSpeed` | Text + Vision | High-Speed Frontier | $4.00 | $0.20 | $20.00 | 1,048,576 | High | Latency-optimized variant of Kimi K3.1. |
| **Mistral** | `Mistral Large 4` | Text + Vision | Frontier / General & Multimodal | $0.70 | $0.07 | $2.10 | 1,000,000 | — | Native vision integrated; 90% cache discount; Batch ~50% off. |
| **Mistral** | `Mistral Small 4` | Text + Vision | Mid-Tier / Unified Open-Weight MoE | $0.15 | — | $0.60 | 256,000 | — | Apache 2.0; merges reasoning, coding, and vision into one model. |
| **Mistral** | `Mistral 5 Flash` | Text + Vision | Fast / High-Efficiency MoE | $0.21 | $0.025 | $0.60 | 1,000,000 | Fast | Built for agentic and coding workloads with 1M context. |
| **Mistral** | `Mistral 5 Nano` | Text + Vision* | Ultra-Light / Routing | $0.105 | $0.0125 | $0.30 | — | Very fast | Lowest-cost Mistral 5 tier; verify vision flag on your endpoint. |
| **Mistral** | `Ministral 3 (14B / 8B / 3B)` | Text + Vision | Edge / Small Models | $0.20 / $0.15 / $0.10 | — | $0.20 / $0.15 / $0.10 | 128,000 (`14B`) | Fast | Apache 2.0; flat input/output rate; multimodal edge lineup. |
| **Mistral** | `Magistral Medium` / `Small` | Text* (Verify Vision) | Reasoning Specialist | $2.00 / $0.50 | — | $5.00 / $1.50 | — | — | Multi-step logic; confirm active deprecation/merge status on La Plateforme. |
| **Muse (Meta)** | `Muse Wonder` (`muse-wonder-1.0`) | Text + Vision + Video/Audio | Frontier / Agentic & Memory | $4.00 | $0.20 | $20.00 | 1,048,576 | — | Flat 1M pricing; strong long-context & Active Memory performance. |
| **Muse (Meta)** | `Muse Wonder Full` | Text + Vision + Video/Audio | Frontier (Subscription Only) | Sub only | — | Sub only | 1,048,576 | — | Reserved for `Muse Code` top subscription tier; not pay-as-you-go API. |
| **Muse (Meta)** | `Muse Spark` (`muse-spark-1.3`) | Text + Vision + Video/Audio | Mid-Tier / General Multimodal | $1.25 | $0.15 | $4.25 | 1,048,576 | — | Flat 1M pricing; Contributor tier (~$0.92) opts into data training. |

*\*Verify exact cached-input discounts and endpoint modality flags (`supportsVision`) against your configured provider API before deploying. `—` denotes no single verified figure confirmed in the December 2026 snapshot.*

---

## 2. Open-Weights / Local Models (Plan Providers — $0 API Cost)

Run open-weight text-gen and multimodal models locally via **Ollama** or any OpenAI-compatible loopback endpoint (`http://127.0.0.1:11434/v1`). Speeds assume **`Q4_K_M` quantization** on a 12–16 GB GPU or Apple Silicon unified memory.

| Available VRAM / RAM | Provider | Model | Vision / Modalities | Example Pull / Host | Approx. Size | Est. Speed (tok/s) | Best For |
| :--- | :--- | :--- | :---: | :--- | :---: | :---: | :--- |
| **8 GB** | Qwen | `Qwen3.5 4B` | Text Only* | `ollama run qwen3.5:4b` | ~2.5–4 GB | ~35–60 | Laptops, fast edits, lightweight routing |
| **16 GB** | Google | `Gemma 4 (12B)` | Text + Vision | `ollama run gemma4:12b` | ~8 GB | ~20–35 | Balanced daily driver, Apache 2.0, multilingual |
| **16 GB** | Qwen | `Qwen3.5 (9B)` | Text Only* | `ollama run qwen3.5:9b` | ~6–8 GB | ~20–35 | Fast coding & multilingual text |
| **16–24 GB** | Mistral | `Ministral 3 (8B / 14B)` | Text + Vision | Open-weight / Apache 2.0 | ~5–10 GB | — | Edge multimodal tasks |
| **24 GB** | Muse (Meta) | `Muse Glimmer 1.5 (30B)` | Text + Vision + Video | Open-weight (Hugging Face / 4-bit) | ~18–20 GB | — | 1M context, strong tool-calling & coding on single GPU |
| **24 GB** | Qwen | `Qwen3.8 (27B)` | Text Only* | `ollama run qwen3.8:27b` | ~19 GB | ~12–22 | Local coding & near-cloud text quality |
| **24 GB** | DeepSeek | `DeepSeek-R1 (32B)` distill | **Text Only** | `ollama run deepseek-r1:32b` | ~19–20 GB | ~12–22 | Deep local reasoning (emits thinking trace) |
| **48–64 GB+** | Qwen | `Qwen4 (35B-A3B)` | Text + Vision* | `ollama run qwen4:35b-a3b` | ~37 GB | ~8–15 | Heavy local coding & multi-step workflows |

*\*Check your exact Ollama/GGUF build's projector (`mmproj`) and `/api/show` capabilities. Missing `mmproj` on a vision model returns `VISION_NOT_SUPPORTED`.*

- **`Q4_K_M` vs. `Q8_0`:** Prefer `Q8_0` (~20–30% slower) when strict JSON/tool-calling syntax accuracy matters more than raw speed.
- **CUDA vs. Apple Silicon:** Dedicated CUDA VRAM yields faster burst `tok/s`; Apple Silicon unified memory loads larger models (27B–35B+) without out-of-memory errors.

---

## 3. Deprecated Models & Sunset News

Monitor this section before pinning model IDs in **My Org**, automations, or default routing. Retired endpoints return HTTP `404` / `400` or transparently route to a successor at the successor's billing rate.

| Provider | Deprecated / Retiring Model(s) | Status & Date | Replacement / Migration Path | Lifecycle & Notice Policy |
| :--- | :--- | :--- | :--- | :--- |
| **OpenAI** | `GPT-3.5 Turbo` snapshots, early `GPT-4` variants, `o1`, `o3-mini`, early `GPT-5` snapshots | **Retired / Phased Out** (rolling 2025–2026 waves) | Migrate to `GPT-6 Luna`, `GPT-6.1 Terra`, `GPT-6.2 Sol`, or `GPT-6.3 Astra` | Typically ~6 months notice for GA models (shorter for previews). Requests after sunset fail with `404`/`400`. |
| **Google Gemini** | `Gemini 4 Argon` (`gemini-4-argon`) | **Deprecated — Dec 2026** | Auto-routed to **`Gemini 4 Carbon`** at Carbon pricing | Google uses documented lifecycle pages and temporary transparent auto-routing before final turn-off. |
| **Google Gemini** | `Gemini 4 Hydrogen` | **Superseded — Dec 2026** | Migrate to **`Gemini Helium`** | Successor maintains 1M context window at `$1.50 / $7.50`. |
| **Google Gemini** | Legacy `Gemini 2.0` / early `2.5` preview endpoints | **Phased Out / Auto-Routed** (2025–2026) | Migrate to `Gemini 2.5 Flash-Lite`, `Gemini 3.8 Flash`, `Gemini Helium`, or `Gemini 4` | Verify Vertex AI vs. AI Studio parity; sunset dates can differ. |
| **Anthropic** | Early `Claude 3` series & early `Claude 4 / 4.5` snapshots | **Retired / Scheduled Sunset** | Migrate to `Claude Haiku 5.5`, `Claude Sonnet 5.6`, `Claude Opus 5.6`, or `Claude Fable 5.2` | Minimum ~60 days notice on direct API (cloud partners manage independent schedules). |
| **Qwen** | Legacy `Qwen-Turbo`, `Qwen3-Max`, early `Qwen3.7-Flash` | **Deprecated / Frozen** on Model Studio & gateways | Migrate to **`Qwen3.8-Flash`**, **`Qwen3.7-Plus`**, or **`Qwen4-Max`** | Older turbo/early flash tags are being retired in favor of current production endpoints. |
| **DeepSeek** | Legacy universal aliases `deepseek-chat`, `deepseek-reasoner`; intermediate `V4 Pro` preview snapshots | **Hard Cutoff / Provider-Specific Sunsets** | Migrate to **`DeepSeek V4.1 Flash`** (multimodal) or **`DeepSeek V4 Pro`** (text-only) | Third-party serverless hosts may sunset preview snapshots earlier than the first-party API. |
| **Moonshot (Kimi)** | `moonshot-v1` series, `kimi-k2.5` | **Retired — Aug 31, 2026** (HTTP `404`) | Migrate to **`kimi-k3.1-pro`** or **`kimi-k3`** | Retired IDs return hard `404` immediately (no soft warning). |
| **Moonshot (Kimi)** | `kimi-k2.6`, `kimi-k2.7-code`, `kimi-k2.7-code-highspeed` | **Retiring — Dec 31, 2026** (closed to new accounts) | Migrate to **`kimi-k3.1-pro`**, **`kimi-k3`**, or **`kimi-k3.1-highspeed`** | Move production org roles off `k2.6`/`k2.7` before Dec 31, 2026. |
| **Mistral** | `Mistral Nemo (12B)`, `Mistral Small 3.2`, `Mistral Medium 3 / 3.1 / 3.5`, early `Pixtral Large`, `Codestral`, `Devstral` | **Active Phase-Out** (late 2026 – mid 2027) | Migrate to **`Mistral Large 4`**, **`Mistral Small 4`**, **`Mistral 5 Flash`**, or **`Ministral 3`** | Standalone vision (`Pixtral`) and code (`Devstral`/`Codestral`) brands are consolidating into unified mainline models. Pin dated tags over `-latest` aliases. |
| **Muse (Meta)** | Legacy `Llama` open-weight series (superseded as Meta's frontier track) | **Transitioning** to Muse ecosystem (2026) | **`Muse Wonder`**, **`Muse Spark`** (API) / **`Muse Glimmer 1.5-30B`** (local open-weight) | Check license terms per release when deploying open weights commercially. |

---

## 4. Published Benchmark Snapshot (Late 2026)

Legacy benchmarks (such as MMLU) are largely saturated or contaminated. Prioritize these evaluations instead:

| Benchmark | What It Measures | Baseline / Context | Late 2026 Frontier Standings (Verified Ranges) | Caveat |
| :--- | :--- | :--- | :--- | :--- |
| **Artificial Analysis Intelligence Index** | Composite knowledge, coding, agents & science (`AA-Briefcase`, `AutomationBench`, `Terminal-Bench`, `FrontierCode`) | Compare with *Cost per Task* & *Time per Task* | Top cluster **~61–65** (`Claude Fable 5.2 Max` ~65, `Claude Opus 5.6 Max` ~65, `GPT-6.3 Astra Max` ~61–64; `Gemini 4 Carbon`/`Neon` and `Muse Wonder` compete tightly in top tier) | Higher reasoning effort increases scores **and** Cost-per-Task/latency. |
| **SWE-bench Verified** | Multi-file GitHub issue resolution in Python repos | Harness-dependent | Frontier & agent harnesses: **~80%–83.5%+** (`Claude 4/5`, `GPT-5/6`); restricted previews **90%+** | Shift ongoing tracking to *SWE-bench Pro* / *FrontierSWE*. |
| **GPQA Diamond** | PhD-level physics, biology & chemistry | Human PhD ~65% | `OpenAI`: **~95%–97%** · `Google Gemini`: **~94.3%–96.5%** · `Anthropic`: **~94.0%–95.0%+** | Tightly clustered at top; pair with coding and speed metrics. |
| **AIME 2026** | Competition-level multi-step math | High-school Olympiad | Leading systems (`GPT-5.5/6 Astra`, `Gemini 3.1 Pro`, etc.): **~97.0%–99.2%** | Near saturation; watch *FrontierMath* for differentiation. |
| **LiveCodeBench** | Post-cutoff competitive programming (`pass@1`) | Contamination-free | Leading reasoning builds (`DeepSeek V4 Pro`, `Gemini 3/4 Pro`, `OpenAI`/`Anthropic` reasoning): **~89%–93.5%** | Strong indicator of pure algorithmic coding strength. |

---

## 5. Vision Error Handling

When an image attachment or captured browser/desktop screenshot is sent to a text-only model (such as **`DeepSeek V4 Pro`** or a text-only local Ollama model without `mmproj`), Zeto emits a standardized error instead of silently dropping the image or showing a raw HTTP blob:

```text
VISION_NOT_SUPPORTED: Model '<model-id>' does not support image/vision inputs. Switch to a multimodal model with vision support or remove the attached image(s).
```

How Zeto detects this **without hardcoded model names**:
1. **Pre-flight metadata check:** During **Fetch Models**, Zeto extracts `supportsVision` (`true` / `false` / `null`) purely from provider API fields (`input_modalities`, `architecture.modality`, `capabilities.vision`, etc.) and returns it in `list_available_models`. If `supportsVision === false` and images are attached, Zeto rejects the turn immediately with `VISION_NOT_SUPPORTED`.
2. **Provider error classification:** If a provider omitted modality metadata during discovery and returns HTTP `400`, `415`, or `422` rejecting image input (e.g., unsupported `image_url`, missing `mmproj`, or multimodal unsupported), Zeto normalizes the error to `VISION_NOT_SUPPORTED` and skips silent fallback masking so the user sees the exact reason.

---

## 6. Cost, Speed & Role Selection Matrix

### What Drives Real Cost & Latency
- **Thinking/output tokens:** Internal reasoning tokens usually bill at the **output rate** (3×–5× input).
- **Prompt caching:** Zeto keeps system prompts, tool schemas, and prior turns cache-ordered, unlocking 75%–98% input discounts where supported.
- **Compaction vs. surcharges:** Lower **Default context setup** (`compactSizeTokens`, e.g. `128K`–`200K`) in **My Org → Settings** to avoid rate jumps (`Claude Haiku 5.5` 5× above 100K).
- **Peak vs. off-peak:** Schedule heavy DeepSeek batch jobs outside weekday UTC peak windows for 50% savings.

### Suggested Role Mapping

| Zeto Role / Tier | Priority | Effort | Best Archetype (Pick from Connected Plan Providers) |
| :--- | :--- | :---: | :--- |
| **My Org — CEO (`executive`)** | Judgment, oversight, approval synthesis | `xhigh` / `max` / `high` | `Claude Opus 5.6`, `GPT-6.3 Astra`, `Gemini 4 Carbon`, `Muse Wonder` |
| **My Org — Reviewer (`reviewer`)** | Independent edge-case, security & policy review | `high` / `xhigh` | High-reasoning model from a **different provider** than the worker |
| **My Org — Manager (`manager`)** | Planning, delegation, spend auditing | `high` / `medium` | `Claude Sonnet 5.6`, `GPT-6.2 Sol`, `Gemini 4 Neon`, `Kimi K3.1 Pro` |
| **My Org — Specialist (`specialist`)** | Legal, finance, architecture, research | `high` / `medium` | `Gemini 4 Carbon/Neon`, `Claude Opus 5.6`, `DeepSeek V4 Pro` (text-only), `Qwen4-Max` |
| **My Org — Worker (`worker`)** | High-volume tasks, edits, multimodal checks | `medium` / `low` | `DeepSeek V4.1 Flash`, `Claude Haiku 5.5`, `GPT-6 Luna`, `GPT-6.1 Terra`, `Gemini Helium`, `Qwen3.8-Flash`, `Mistral Small 4` |
| **Main Assistant (Interactive)** | Fast streaming + tool orchestration + visuals | `medium` | `Claude Sonnet 5.6`, `GPT-6.2 Sol`, `Gemini 4 Neon`, `Muse Spark` |
| **Coding & Refactoring** | Repository-level patches & tests | `high` | `Claude Opus/Sonnet 5.6`, `Gemini 4 Neon`, `Qwen4-Max`, `DeepSeek V4 Pro`, `Mistral 5 Flash` |
| **Local / Air-Gapped (`$0` API)** | Privacy & offline execution | `Q4_K_M` / `Q8_0` | `Muse Glimmer 1.5 (30B)`, `Gemma 4 (12B)`, `Qwen3.8 (27B)`, `DeepSeek-R1 (32B)` |

---

## 7. Configuring Cost Tracking in Zeto (`my_org_model_pricing_v1`)

WGO dashboards compute estimated API spend from KV key `my_org_model_pricing_v1` (defaults to **`$0.00`** when unconfigured — no hardcoded runtime prices):

```json
{
  "defaultUsdPerMillion": 0.0,
  "rates": {
    "<provider-model-id>": 3.60,
    "<economy-model-id>": 0.45,
    "<local-ollama-model-id>": 0.0
  }
}
```

- Exact case-insensitive lookup via `estimate_cost_usd_with_rates`: `cost_usd = (total_tokens / 1,000,000) * usdPerMillion`.
- **Blended rate formula** (e.g., 80% input / 20% output): `blended = 0.8 * effective_input_rate + 0.2 * output_rate`.

---

## 8. Keeping This Guide Updated

1. Check live rankings and throughput at [Artificial Analysis](https://artificialanalysis.ai/models).
2. Verify pricing, caching, batch, peak/off-peak, vision support, and deprecations on the official docs for all **8 plan providers** (OpenAI, Google Gemini, Anthropic, Qwen, DeepSeek, Moonshot, Mistral, Muse).
3. Move retired/deprecated models into Section 3 with dates and replacement IDs instead of silently deleting them.
4. Keep runtime code (`src/`, `src-tauri/`) free of hardcoded model names, prices, and vision maps.
5. Bump **Last Verified** at the top and commit directly to `main` so `https://github.com/zetbros/zeto/blob/main/docs/MODELS.md` stays current.
