# 04 — Model hosting for live AI trading competitions

*Research date: 2026-12-11. Scope: the model side only (hosting and running the models that make trading decisions, fairly and safely). The trading simulator is out of scope.*

**How to read this report**

- **Sourced facts** carry an inline link. Many sources are vendor documentation, which changes between versions. Where only secondary or aggregator sources were available, the text says so.
- Paragraphs marked **Inference:** are my own reasoning, estimates or recommendations. They are not claims made by the sources.
- Version numbers move fast. Re-check everything marked "verify" against the exact versions you pin.

---

## Executive summary

| Question | Recommendation (inference, based on the sources below) |
|---|---|
| 1. Shared LLM serving | Use **vLLM** at a pinned version and container digest, with **SGLang** as the benchmarked alternative. Do not use TGI, which has been in maintenance mode since Dec 2025. Make the model answer through `response_format: json_schema`, not the tool-calling API. Use a mixture-of-experts model with about 3–4B active parameters and thinking turned off. Candidates are **Qwen3.5-35B-A3B**, **Gemma 4 26B-A4B** and **gpt-oss-20b**. Qwen4-35B-A3B came out on Dec 4, 2026 and is too new to pin without rehearsal. Budget **2–4 H100/H200-class GPUs** for 48–160 seats at a **10–15 s turn**. Rental for the event plus rehearsals costs **hundreds of US dollars** on specialist clouds and about **$1–1.5k** on hyperscalers. |
| 2. Fairness and reproducibility | Make latency irrelevant: give every seat the same snapshot and apply all answers at turn close, so only *timeouts* matter. Allow one outstanding call per seat, shuffle dispatch order each turn, set `cache_salt` per team, and keep p99.9 latency far below the deadline. Seeded sampling is **not** reliably reproducible under continuous batching. Even the vendors' deterministic modes have documented gaps. **Record and replay is the only safe audit path**, and the deterministic mode is optional extra help. |
| 3. Untrusted player models | Accept **data-only submissions**: ONNX with standard operators, or safetensors for an organizer-defined set of architectures. Accept no pickle, no TorchScript, no custom ops and no containers. The runner, which you trust, executes them in a no-network sandbox. Enforce VRAM by hardware: **a MIG slice or whole GPU per seat**, or the new cgroup `dmem` hard limits. Use NVML only for measurement. Verify hashes on the exact bytes that get loaded. |
| 4. Decision loop | Give a compact, labelled snapshot with ordering stated explicitly, plus a small memo the model carries between turns. Use a fixed JSON action schema with numeric bounds and a short spectator-facing rationale. Tools are action verbs only, because one call per turn leaves no room for information-gathering round trips. Use a 10–15 s cadence. |
| 5. Variance | Nobody has published direct evidence for 15-minute heats. Adjacent studies show run-to-run variance can **match or exceed** the differences between models. Use **common random numbers**, meaning the same market seeds per copy index for all teams. Start with **5 copies**, then size the final count from rehearsal measurements using a reliability formula. |
| 6. Metering | vLLM reports OpenAI-style `usage`. A purpose-built proxy should reserve the worst-case cost before each call and settle after it. It should re-count tokens with the pinned tokenizer and write a hash-chained ledger. LiteLLM's budgets work from a database and are a weaker fit for exact per-call wallets. |

---

## 1. Serving one shared open-weights LLM to all entrants (Fine Print)

### 1.1 Serving stacks: what the sources say

**vLLM**
- **Structured output.** It supports `json`, `regex`, `choice`, `grammar` (EBNF) and `structural_tag` constraints. JSON schemas go through the OpenAI-compatible `response_format: {type: "json_schema"}`, and the other constraints go through `extra_body.structured_outputs`. The backends are `xgrammar` and `guidance`, and the default is `auto`. `lm-format-enforcer` was removed in v0.35.0, and the old `guided_*` fields were removed in v0.12.0 ([vLLM structured outputs docs](https://docs.vllm.ai/en/latest/features/structured_outputs/)).
- **Tool calling.** `tool_choice` can be `auto`, `required`, a named tool, or `none`. Named and required calls use structured outputs, but the docs say "You are guaranteed a validly-parsable function call — not a high-quality one". Schema adherence depends on the parser and the `strict` flag. Auto mode "may occasionally" produce malformed arguments ([vLLM tool calling docs](https://docs.vllm.ai/en/latest/features/tool_calling/)).
- **Seeds and determinism.** Seeds are set per request. Recent reproducibility docs say the online server can only be reproducible through **batch invariance**, and even then only on the same hardware and the same vLLM version ([v0.29 reproducibility docs](https://docs.vllm.ai/en/v0.29.0/usage/reproducibility/)). Older docs said online serving "does not support reproducibility" ([v0.10 docs](https://docs.vllm.ai/en/v0.10.0/usage/reproducibility.html)).
- **Scheduling.** The default policy is `fcfs`. There is also a `priority` mode where each request carries a priority value. `max_num_seqs` defaults to 128 ([scheduler config](https://docs.vllm.ai/en/v0.22.0/api/vllm/config/scheduler/)).
- **Prefix cache isolation.** A per-request `cache_salt` keeps different tenants from reusing each other's prefix cache ([prefix caching design](https://docs.vllm.ai/en/latest/design/prefix_caching.html)).
- **Release cadence.** v0.30.0 shipped on 2026-09-22 ([summary](https://ai-tldr.dev/releases/vllm-v0-30-0/)), followed by v0.31 ([newreleases](https://newreleases.io/project/pypi/vllm/release/0.31.0)). An Azure write-up from October 2026 used v0.31–v0.32 ([Microsoft Tech Community](https://techcommunity.microsoft.com/blog/AppsonAzureBlog/qwen3-8-flash-next-on-two-h100s-in-an-azure-spot-vm/4563893)). The docs already mention v0.35.

**SGLang**
- **Structured output.** XGrammar is the default grammar backend, with Outlines and llguidance as alternatives. It supports JSON schema through `response_format`, regex and EBNF through `extra_body`, and `structural_tag` for tool-style output. Only one constraint is allowed per request ([SGLang structured outputs](https://docs.sglang.io/docs/advanced_features/structured_outputs)).
- **Determinism.** `--enable-deterministic-inference` uses batch-invariant operators. Per-request `sampling_seed` is supported. Radix (prefix) cache works under determinism only with the fa3, fa4, triton and ascend attention backends, not with FlashInfer ([SGLang deterministic inference](https://docs.sglang.io/docs/advanced_features/deterministic_inference); [LMSYS blog, 2025-09-22](https://www.lmsys.org/blog/2025-09-22-sglang-deterministic)).

**Hugging Face TGI**
- TGI is in **maintenance mode** and accepts only minor fixes. Secondary sources date the banner to Dec 11, 2025 ([TGI docs](https://huggingface.co/docs/text-generation-inference/index)).

**llama.cpp server**
- **Batching and seeds.** It has parallel slots with continuous batching, and the seed is set per request ([server README, Debian mirror](https://sources.debian.org/src/llama.cpp/7965%2Bdfsg-1/tools/server/README.md)).
- **JSON schema.** `json_schema` is converted to GBNF, but only a subset of JSON Schema is supported ([GBNF guide](https://raw.github.com/ggerganov/llama.cpp/master/./grammars/README.md)).
- **Security history.** GGUF parsing has repeated memory-safety CVEs, covered in §3.

**TensorRT-LLM (`trtllm-serve`)**
- It offers guided decoding through xgrammar or llguidance, configured in a YAML file. It accepts JSON schema, regex and EBNF through an OpenAI-compatible `response_format`. Structural tags require xgrammar ([TRT-LLM guided decoding](https://nvidia.github.io/TensorRT-LLM/latest/features/guided-decoding.html)).

**Head-to-head benchmarks**
- I found **no rigorous, version-matched public benchmark** of structured-output performance comparing vLLM and SGLang. Blog comparisons repeat figures that seem to trace back to a single source, and they advise benchmarking on your own workload ([Spheron, 2026](https://www.spheron.network/blog/vllm-vs-sglang-2026/); [DEV comparison](https://dev.to/jangwook_kim_e31e7291ad98/llm-inference-engines-compared-2026-vllm-vs-sglang-vs-tgi-vs-max-4fpo)).

**Comparison table (inference, built from the facts above)**

| | vLLM | SGLang | llama.cpp server | TRT-LLM | TGI |
|---|---|---|---|---|---|
| JSON-schema constrained output | Yes (xgrammar/guidance) | Yes (xgrammar default) | Subset of JSON Schema | Yes (xgrammar/llguidance) | Maintenance only |
| Tool calling | Yes; schema guarantee only for named/required + strict | Yes (structural tags) | Yes (template-dependent) | Yes | — |
| Per-request seed | Yes | Yes (`sampling_seed`) | Yes | Yes | — |
| Batch-invariant/deterministic mode | Beta (`VLLM_BATCH_INVARIANT=1`) | Yes (`--enable-deterministic-inference`) | Not documented | Not found | — |
| Many short concurrent requests | Strong | Strong | Weaker at high concurrency (inference) | Strongest on NVIDIA (inference) | — |
| Operational simplicity | One container, huge community | One container | Simplest; best for CPU/small models | More config, closely tied to the NVIDIA stack | Avoid |

**Inference: recommendation for the stack**
- Use vLLM at a pinned release, by container image digest.
- Benchmark SGLang on the same workload in rehearsal, and switch only if it is clearly better at p99 for your prompt shape.
- Use `response_format: json_schema` for the action output rather than the tool-calling API. It gives a hard grammar guarantee without depending on a model-specific tool parser.
- Keep the "tools" as action verbs inside the schema. A `oneOf` over action types gives you tools without the tool-call machinery.

### 1.2 Candidate open-weights models (late 2026)

**Facts from the sources**
- **Qwen3.5.** Released Feb 2026 under Apache 2.0. The medium models are 27B dense, 35B-A3B (MoE) and 122B-A10B ([VentureBeat](https://venturebeat.com/technology/alibabas-new-open-source-qwen3-5-medium-models-offer-sonnet-4-5-performance); [Alibaba Cloud blog](https://www.alibabacloud.com/blog/qwen3-5-towards-native-multimodal-agents_602894)).
- **Qwen4-35B-A3B.** Weights released **2026-12-04** under Apache 2.0. It is a multimodal MoE with about 3B active parameters, reasoning levels that can be switched off, and support in vLLM, SGLang and llama.cpp ([TechNode](https://technode.com/2026/12/04/alibaba-opens-qwen4-35b-a3b-with-multimodal-input-and-million-token-context/)).
- **Gemma 4.** Released under Apache 2.0, with sizes E2B, E4B, 26B MoE (3.8B active) and 31B dense. The model card also lists a 12B. It has native function calling and structured JSON output ([Google blog](https://blog.google/innovation-and-ai/technology/developers-tools/gemma-4/); [model card](https://ai.google.dev/gemma/docs/core/model_card_4)).
- **gpt-oss-20b and 120b.** Released Aug 2025 under Apache 2.0, with 3.6B and 5.1B active parameters ([OpenAI](https://openai.com/index/introducing-gpt-oss/)). I found no successor. Both appear in vLLM's list of models **validated for batch invariance**, alongside Qwen3 dense/MoE, Qwen2.5, Llama 3.1/3.2 and DeepSeek V3 ([vLLM batch invariance](https://docs.vllm.ai/en/v0.26.0/features/batch_invariance/)).
- **Ministral 3.** Released Dec 2025 under Apache 2.0 in 3B, 8B and 14B sizes ([Mistral](https://mistral.ai/news/mistral-3)).
- **Mistral Small 4.** Released Mar 2026 under Apache 2.0. A secondary source puts it at 119B MoE, which is too large for this use ([Mistral](https://mistral.ai/news/mistral-small-4/)).
- **Unverified names.** Aggregator pages list other names, such as "GLM-5.3-Flash" and "Qwen3.8-27B", that I could not confirm against model cards ([agentspulse](https://agentspulse.github.io/tutorials/best-open-weight-models/)). Qwen3.8-Flash-Next (125B total, 6B active) exists under a non-Apache "qwen-community" license and needs two H100s ([Azure write-up](https://techcommunity.microsoft.com/blog/AppsonAzureBlog/qwen3-8-flash-next-on-two-h100s-in-an-azure-spot-vm/4563893)).

**Inference: which model to pick**
- For a 5-second deadline with dozens to hundreds of concurrent seats, choose a **MoE with about 3–4B active parameters and FP8 weights**. Dense 27–32B models are about 2.5× slower per token at the same concurrency (see §1.3).
- **Shortlist:** **Qwen3.5-35B-A3B** (mature, Apache 2.0), **Gemma 4 26B-A4B** (native JSON and function calling), and **gpt-oss-20b**. gpt-oss-20b is the most conservative choice and is validated for batch invariance. It uses a reasoning-first "harmony" format, so you would set reasoning effort to its minimum.
- **Qwen4-35B-A3B** is attractive, but it is one week old. Serving-stack support, chat templates and tool parsers usually need a few releases to settle, so pin it only if it passes rehearsal.
- Choose by a rehearsal bake-off on the real task. The criteria are valid-JSON rate, p99 latency under load, sensitivity to the team prompt (a good model makes prompts *matter*), and absence of degenerate behaviour.
- **Turn thinking or reasoning off.** If you want visible reasoning, make it a bounded `rationale` string inside the schema (for example `maxLength: 280`). That doubles as stream commentary.

### 1.3 Sizing the load

**Measured data points (sources)**
- **Qwen3-30B-A3B-Instruct-2507-FP8 on one H100 NVL, vLLM v0.18,** prefix caching off, about 336 input tokens and 256 output tokens ([benchmark](https://zhujun98.github.io/projects/llm-deployment.html)):
  - **Concurrency 32:** TTFT p50 375 ms (p99 510), TPOT about 11.9 ms, E2E p50 3.4 s, 9.3 req/s.
  - **Concurrency 64:** TTFT p50 464 ms (p99 912), TPOT about 15.1 ms, **E2E p50 4.3 s**, 14.8 req/s, about 3,776 output tok/s.
- **Qwen3-32B-FP8 (dense), same GPU,** concurrency 64: TPOT about 37 ms, E2E p50 10.8 s ([same source](https://zhujun98.github.io/projects/llm-deployment.html)).
- **A 125B/6B-active model on 2× H100 NVL** (Azure, Oct 2026): about 400–450 tok/s total once eight or more agents were running. TTFT p95 rose into the tens of seconds at higher agent counts ([Azure write-up](https://techcommunity.microsoft.com/blog/AppsonAzureBlog/qwen3-8-flash-next-on-two-h100s-in-an-azure-spot-vm/4563893)). This shows that the queueing cliff is real.

**Inference: what this means for Fine Print**

*Deadline versus output length*
- Under load a 3B-active MoE decodes at roughly **12–25 ms per token per request**. A 5 s deadline therefore allows about 150–300 output tokens, not 2,048.
- The 2,048-token cap will never bind before the deadline. **Output length is the main lever.**
- Design the schema so a full 8-action answer plus a rationale is about **150–300 tokens**. Set `max_tokens` to about 512, so an answer that is cut off fails fast and visibly.
- **Prompt length matters too.** Each call carries roughly 1.5–3k input tokens: the system rules (about 0.5–1k), the team prompt (≤1,024 bytes, about 250–350 tokens) and the observation. Prefill for 100–160 simultaneous calls can take seconds on one GPU. Prefix caching of the system and team prompt helps, but per-seat observations stay unique.

*Seat counts and sustainable rates*
- Seats are teams × copies: 16 × 3 = **48** at the low end, 32 × 5 = **160** at the high end.
- A rough planning number for one H100-class GPU is **about 10–15 decisions per second** sustained, at a 5 s p99 with about 2k input and about 200 output tokens. Measure this in rehearsal.

| Seats | Turn cadence | Average req/s | Burst if fully synchronous | GPUs (H100/H200-class, inference) |
|---|---|---|---|---|
| 48 | 10 s | 4.8 | 48 | 1 is likely sufficient; **2** for headroom and failover |
| 96 | 10 s | 9.6 | 96 | 2–3 |
| 160 | 15 s | 10.7 | 160 | 3–4 |
| 160 | 10 s | 16 | 160 | **4** (or 2× B200) |
| 160 | 5 s | 32 | 160 | 6–8; not recommended |

**Inference: cadence and bursts**
- A **10–15 s turn** gives 60–90 decisions per 15-minute heat. That is enough samples per copy, readable for spectators, and comfortably inside the GPU budget.
- Avoid bursts. If each copy runs in its own market instance, which I recommend (§5), turns do not need to be globally synchronous. Stagger the seats into cohorts offset across the turn, for example four cohorts 2.5 s apart. This flattens a 160-request burst into four bursts of 40 at no fairness cost.
- If all seats share one market, every seat must see the same snapshot and actions must apply at turn close (§2).

**Cost (sources plus arithmetic)**
- **Prices.** H100 on-demand runs about **$2–4 per GPU-hour** on specialist clouds such as Lambda, RunPod and Vast, and about **$7–12** at hyperscalers. Prices rose roughly 40% between Oct 2025 and Mar 2026 ([IntuitionLabs comparison](https://intuitionlabs.ai/articles/h100-rental-prices-cloud-comparison); [Spheron](https://www.spheron.network/blog/h100-price-per-hour-2026/)). RunPod lists H200 at about $4.3–5.3/hr and B200 at about $9/hr ([RunPod pricing](https://www.runpod.io/pricing)).
- **Inference: estimate.** Four GPUs × about 30 hours (a 3-hour event slot, three 4-hour rehearsals, and about 15 hours of benchmarking) is about **120 GPU-hours**. That is about **$250–500** on specialist clouds and **$850–1,500** on hyperscaler on-demand, plus a spare node. The order of magnitude is **hundreds of dollars, not thousands**.
- **Reserve capacity.** H100 and H200 availability on a given day is the real risk, so reserve ahead and keep a second provider ready.

---

## 2. Fairness and reproducibility of shared inference

### 2.1 What affects latency per entrant (sources)

- **Batch size changes the numbers.** Default kernels give different numerical results depending on batch size, and batch size depends on server load ([Thinking Machines, Sep 2025](https://thinkingmachines.ai/blog/defeating-nondeterminism-in-llm-inference/); [Simon Willison summary](https://simonwillison.net/2025/Sep/11/defeating-nondeterminism)).
- **Queueing.** Under FCFS, requests past `max_num_seqs` wait in the queue ([vLLM scheduler](https://docs.vllm.ai/en/v0.22.0/api/vllm/config/scheduler/)). TTFT grows sharply with concurrency. In the benchmark above, p99 TTFT doubled between concurrency 32 and 64 ([benchmark](https://zhujun98.github.io/projects/llm-deployment.html)).
- **Prefix caching.** A cache hit visibly cuts time-to-first-token. That difference is a **timing side channel**: one study found 86% per-token hit detection on vLLM and was able to recover prompts ([Early Bird, arXiv 2409.20002](https://arxiv.org/abs/2409.20002)). vLLM's `cache_salt` isolates the cache per tenant ([vLLM prefix caching](https://docs.vllm.ai/en/latest/design/prefix_caching.html)).
- **Fair-share scheduling.** Research proposals exist. The Virtual Token Counter (OSDI '24) gives a 2× bound on service difference between backlogged clients ([USENIX](https://www.usenix.org/conference/osdi24/presentation/sheng)). Equinox proposes two counters ([arXiv 2508.16646](https://arxiv.org/abs/2508.16646)). I found no evidence that either ships as a standard flag in vLLM or SGLang.
- **Cancellation.** When a client disconnects, vLLM aborts the request. There is no documented server-side per-request deadline ([vLLM forum](https://discuss.vllm.ai/t/how-is-vllm-handling-internal-queue-requests/2615); [arXiv 2611.08684](https://arxiv.org/abs/2611.08684)).

### 2.2 Giving every seat equal service (inference)

1. **Make latency irrelevant to outcomes.** Every seat gets its observation at turn open. Answers that arrive before the deadline are applied **at turn close**, in a fixed order the simulator decides, never in arrival order. Queue position then affects only the chance of a timeout, and fairness reduces to "no seat times out because of infrastructure".
2. **One outstanding call per seat**, enforced by the orchestrator. Seats never call the model server directly, so teams cannot send probe queries. This also removes most of the side-channel risk.
3. **Shuffle dispatch order every turn** with a logged seed, so no seat is consistently first or last in prefill.
4. **Spread each team's copies across replicas.** With R vLLM replicas, put copy *i* of every team on replica *i* mod R. Any replica-level slowdown then hits all teams equally.
5. **Use identical request parameters for all seats**: the same `max_tokens`, sampling settings, schema and system prompt.
6. **Set `cache_salt` per team.** This prevents cross-team cache timing effects. The cost is re-prefilling the shared system prompt once per team, which is negligible.
7. **Set an SLO margin.** Choose the deadline so that p99.9 E2E in rehearsal is at most about 60% of the deadline: p99.9 ≤ 3 s for a 5 s deadline.
8. **Use a void-turn rule.** If the platform's own timeout rate in a turn exceeds a threshold, say 2% of seats, or if a replica fails, **void the turn for everyone**: no actions are applied for anyone. Do not penalise only the unlucky seats. Publish this rule.
9. **Do not use priority scheduling** to "help" lagging seats. It adds a policy surface you would have to justify. Fixed cohorts and enough headroom are simpler.

### 2.3 Is seeded sampling reproducible under continuous batching?

**Sources: known causes of nondeterminism**
- **Batch-size dependence.** Reduction order inside matmul, RMSNorm and attention changes with batch size. Seeds do not fix this ([Thinking Machines](https://thinkingmachines.ai/blog/defeating-nondeterminism-in-llm-inference/)).
- **Prefix caching, chunked prefill and dynamic batching** cause variation even at temperature 0 ([LMSYS](https://www.lmsys.org/blog/2025-09-22-sglang-deterministic)).
- **Tensor-parallel size** changes outputs even with batch-invariant kernels ([arXiv 2511.17826](https://arxiv.org/abs/2511.17826)).
- **Hardware and engine version.** Reproducibility is promised only on the same hardware and the same vLLM version ([vLLM reproducibility](https://docs.vllm.ai/en/v0.29.0/usage/reproducibility/)).
- **Production deterministic modes still diverge.** The Vosti paper (Sep 30, 2026) reports that vLLM's batch-invariant mode and SGLang's deterministic mode "produce different logits under some execution variations". The variations it tests are batch composition, chunking, prefill versus decode, and KV reuse or eviction ([arXiv 2609.38981](https://arxiv.org/abs/2609.38981)). It is a preprint.

**Sources: what deterministic modes cost**
- vLLM's mode is **beta**. It requires compute capability ≥ 8.0, "may reduce performance", and disables custom all-reduce under tensor parallelism ([vLLM batch invariance](https://docs.vllm.ai/en/v0.26.0/features/batch_invariance/)).
- LLM-42 measured overhead of up to about 56% for SGLang's deterministic mode, and found its batch-invariant matmul kernel about 63% slower than cuBLAS. I took these figures from search snippets of [arXiv 2601.17768](https://arxiv.org/abs/2601.17768) and did not read them in the full text.

**Inference: conclusion**
- **Record and replay is the only safe audit path.** That confirms the maintainers' plan.
- A deterministic mode is *useful but not sufficient*. It lets you spot-check a disputed turn by re-execution, but a mismatch would prove nothing.
- Enable batch invariance only if rehearsal shows it still meets the p99 target. Otherwise leave it off and rely entirely on the record.
- The record, not a re-run, is the ground truth for scoring.

### 2.4 What must be pinned and logged (inference, informed by the sources above)

**Pin per event, and publish a manifest of these:**
- **Model weights:** model repo plus revision commit, and a per-file SHA-256 of the weights.
- **Tokenizer files:** `tokenizer.json`, `tokenizer_config.json` and the **chat template**. The template is a frequent source of silent drift.
- **Generation config:** `generation_config.json`, whose defaults can override your sampling settings.
- **Quantization:** the method and a checksum of the quantized artifact.
- **Serving engine:** name, version and commit, plus the **container image digest**.
- **Grammar backend:** xgrammar or guidance, and its version. The structured-output backend ships separately from the engine.
- **Hardware and drivers:** CUDA, driver, GPU SKU, count and topology, and TP/PP size.
- **Engine flags:** `max_num_seqs`, chunked prefill, prefix caching, `VLLM_BATCH_INVARIANT`, speculative decoding (off is recommended), KV cache dtype, `max_model_len` and the structured-output backend.
- **Prompts and schema:** the system prompt text and hash, and the JSON schema and hash.

**Log every call:**
- **Identity:** seat, team, copy index, heat, turn, and the team-prompt version hash.
- **Input:** the fully rendered prompt (the token IDs if possible, otherwise the exact text plus template hash).
- **Request settings:** sampling parameters including `seed`, the `cache_salt`, and the replica ID.
- **Timing:** dispatch time, first-token time, completion time, and the deadline.
- **Output:** the raw output text, the finish reason, and `usage`.
- **Validation and effect:** the validation result, the parsed actions, and the actions applied (or "timeout" or "invalid").

**Make the record tamper-evident:**
- Hash-chain the records per heat.
- Publish the chain head after each heat.

---

## 3. Running untrusted, player-trained models under a hard VRAM cap (Stop Hunt, The Squeeze)

### 3.1 How other competitions take submissions (sources)

- **Kaggle code competitions.** The notebook is re-run offline against a hidden test set, with internet access turned off ([TDS on offline kernels](https://towardsdatascience.com/easy-kaggle-offline-submission-with-chaining-kernels-30bba5ea5c4d); [Kaggle FAQ mirror](https://huggingface.co/datasets/VenkatManda/KaggleQuestions)). In AIMO Progress Prize 3 (closed Apr 2026), one entrant reports a single H100 80GB and a 5-hour limit ([arXiv 2603.27844](https://arxiv.org/html/2603.27844v1)).
- **Kaggle simulation competitions.** Agents ship as a `.tar.gz` with `main.py` at the top level ([Lux S3 kit README mirror](https://githubrp.bychv-a.workers.dev/Lux-AI-Challenge/Lux-Design-S3/blob/main/kits/python/README.md)). The environment enforces `agentTimeout`, `actTimeout` and `runTimeout` ([kaggle-environments](https://github.com/Kaggle/kaggle-environments)). This is code submission: Kaggle trusts its own sandbox, not the code.
- **AIcrowd.** Repositories plus Dockerfiles. The platform builds the image, `gpu: true` goes in `aicrowd.json`, and the container runs as a non-root user ([AIcrowd forum](https://discourse.aicrowd.com/t/updated-customize-dockerfile-for-both-phase/7882); [forum](https://discourse.aicrowd.com/t/which-docker-image-is-used-for-my-submissions/2600)).
- **NeurIPS 2023 LLM Efficiency Challenge.** One GPU (A100 40GB or 4090) for 24 hours. Organizers replicated the top entries' fine-tuning ([challenge site](https://llm-efficiency-challenge.github.io/challenge); [paper, arXiv 2503.13507](https://arxiv.org/abs/2503.13507)).
- **IMC Prosperity, a trading competition.** Teams submit Python algorithms run by IMC's simulator, with a final submission window per round ([IMC Prosperity wiki](https://imc-prosperity.notion.site/Game-mechanics-overview-19ee8453a0938117aa68e81abde3c103)).
- **Gaps.** I found no public trading or agent arena that accepts *trained weights* under a VRAM cap, and no MLPerf-style rule set relevant to untrusted code. MLPerf assumes trusted submitters.

### 3.2 Submission formats and their security trade-offs (sources plus inference)

| Format | Risk (sources) | Assessment (inference) |
|---|---|---|
| **Pickle / `torch.load`** | Deserialization runs code. CVE-2025-32434 achieved RCE even with `weights_only=True` in torch ≤ 2.5.1 ([NVD](https://nvd.nist.gov/vuln/detail/CVE-2025-32434)) | **Reject.** |
| **TorchScript** | Officially **deprecated** in favour of `torch.export` ([PyTorch 2.9 docs](https://docs.pytorch.org/docs/2.9/jit.html)) | Reject: deprecated, and it carries arbitrary graph code. |
| **`torch.export` / ExecuTorch `.pte`** | The PyTorch-recommended successor | Possible later. Its threat model is less studied than ONNX's. |
| **ONNX** | Data-only graph, but the loader has a history of path-traversal and symlink CVEs through `external_data` (CVE-2022-25882, CVE-2024-27318, CVE-2025-51480, and CVE-2026-34447, fixed in onnx 1.21.0) ([NVD](https://nvd.nist.gov/vuln/detail/CVE-2024-27318); [OSV](https://osv.dev/vulnerability/GHSA-p433-9wv8-28xj); [NVD](https://nvd.nist.gov/vuln/detail/CVE-2025-51480)). Custom operators are native shared libraries registered with ONNX Runtime ([ORT custom ops](https://onnxruntime.ai/docs/reference/operators/add-custom-op.html)) | **Recommended** for small numeric models, with these rules: standard ops only, a pinned opset, **no custom-op libraries**, single-file models (no external data), and pinned, patched onnx and ORT. |
| **safetensors + organizer-defined architecture** | No code execution by design. An NVIDIA product note, which I saw only quoted in search results and did not open, says safetensors weights are unaffected by CVE-2025-32434 because `torch.load` is not used. I found no formal audit in this search | **Recommended**. It is the most restrictive and safest option: entrants send tensors plus a hyperparameter JSON for one of a few organizer-written model classes. It is also the natural path to small LLMs, using architectures your pinned vLLM supports with `trust_remote_code` off. |
| **GGUF (llama.cpp)** | Repeated heap overflows in GGUF parsing: TALOS-2024-1913 (code execution), CVE-2025-53630, and CVE-2026-27940, a bypass fixed in b8146 ([Talos](https://talosintelligence.com/vulnerability_reports/TALOS-2024-1913); [NVD](https://nvd.nist.gov/vuln/detail/CVE-2025-53630); [GHSA](https://github.com/ggml-org/llama.cpp/security/advisories/GHSA-3p4r-fq3f-q74v)) | Acceptable only in a sandbox with a pinned, patched build. Prefer safetensors. |
| **Full container image** | NVIDIA Container Toolkit hooks have had escape CVEs from crafted images (CVE-2025-23266 "NVIDIAScape", CVSS 9.0, fixed in 1.17.8; CVE-2025-23359) ([NVD](https://nvd.nist.gov/vuln/detail/CVE-2025-23266); [Wiz](https://wiz.io/blog/nvidia-ai-vulnerability-cve-2025-23266-nvidiascape)) | **Reject** for a live event. It gives the widest attack surface and allows hidden network and timing tricks. |

### 3.3 Enforcing and measuring a VRAM cap (sources)

**MIG (Multi-Instance GPU)**
- Hardware partitions with **dedicated memory and compute plus error isolation**, available on Ampere and later ([MIG user guide](https://docs.nvidia.com/datacenter/tesla/mig-user-guide/latest/supported-mig-profiles.html)).
- An H100 80GB splits into seven `1g.10gb` instances of about 9,984 MiB each ([GPU Operator MIG](https://docs.nvidia.com/datacenter/cloud-native/gpu-operator/26.3/gpu-operator-mig.html)).
- **This is a hard limit**, but the slice sizes are fixed.

**cgroup v2 `dmem` limits through `nvidia-smi memory-limits`**
- This is new, and NVIDIA documents it for driver r615 and later on kernel 6.14 and later ([NVIDIA Dynamo MPS/dmem guide](https://docs.nvidia.com/dynamo/latest/many-model-serving/per-gpu-compute-and-memory-limits-with-mps)).
- "The hard limit is enforced at allocation time." Going past it returns `CUDA_ERROR_OUT_OF_MEMORY`. The limit is set per container cgroup and can be anything, not just a slice size.
- Memory bandwidth is **not** partitioned. Setting the limit requires root, and MIG must be off.
- **This is a hard limit**, but very new, so rehearse it.

**CUDA MPS pinned-memory limits**
- The same NVIDIA guide notes that clients can lower their own limits through `CUDA_MPS_PINNED_DEVICE_MEM_LIMIT`, and that "a tenant can also escape its memory limit this way, so use `dmem` limits where enforcement matters" ([same guide](https://docs.nvidia.com/dynamo/latest/many-model-serving/per-gpu-compute-and-memory-limits-with-mps)).
- Several failure modes silently remove the limits, such as a wrong pipe directory or an unseen GPU.
- **This is effectively honour-system** against untrusted code.

**Framework caps**
- Examples are PyTorch's per-process memory fraction, vLLM's `--gpu-memory-utilization` and ONNX Runtime arena limits.
- **Inference:** these only bind code that cooperates. They are honour-system if the entrant controls code, but **effectively hard if only your runner code runs** (data-only formats).

**NVML polling**
- `usedGpuMemory` is a current-usage snapshot, not a peak. It is unavailable under Windows WDDM ([NVML docs](https://docs.nvidia.com/deploy/nvml-api/structnvmlProcessInfo__t.html)).
- Users report wrong or zero values inside containers on some drivers ([NVIDIA forum](https://forums.developer.nvidia.com/t/nvmldevicegetcomputerunningprocesses-v3-inside-container-reporting-invalid-memory-usage-number/294682)).
- **This measures; it does not enforce.**

**One small GPU per seat**
- **This is a hard limit**, and the simplest one to explain to entrants.

### 3.4 Sandboxing GPU workloads (sources)

- **gVisor (`runsc --nvproxy`).** Supports CUDA on a strict list of driver versions that tracks GKE ([gVisor GPU docs](https://gvisor.dev/docs/user_guide/gpu)). A 2026 issue report says nvproxy exposed all host GPUs when used with the NVIDIA DRA driver. That is a tenant-isolation breach ([mirrored gVisor issue](https://upd.dev/google/gvisor/issues/13620)). Avoid DRA with gVisor.
- **Kata Containers with VFIO passthrough.** Supported by NVIDIA's GPU Operator. A node is dedicated to passthrough workloads, and vGPU is not supported in that mode ([GPU Operator + Kata](https://docs.nvidia.com/datacenter/cloud-native/gpu-operator/latest/gpu-operator-kata.html)). Confidential Containers adds TEEs and is partly Early Access ([NVIDIA Confidential Containers](https://docs.nvidia.com/datacenter/cloud-native/confidential-containers/latest/index.html)).
- **Firecracker.** No released GPU passthrough. VFIO work was under way in 2026, and Cloud Hypervisor is the usual alternative ([Firecracker issue #849](https://github.com/firecracker-microvm/firecracker/issues/849); [Depot](https://depot.dev/blog/differences-between-qemu-and-cloud-hypervisor)).
- **Plain containers.** Their security depends on a patched NVIDIA Container Toolkit, because the hook path is part of the trust boundary (see the CVEs above).

### 3.5 Verifying that the weights that run are the committed weights

**Sources**
- OpenSSF Model Signing (OMS) builds a manifest of per-file hashes for a model directory and signs it, using Sigstore or a PKI ([Google security blog](https://blog.google/security/taming-wild-west-of-ml-practical-mode/); [Red Hat](https://next.redhat.com/2025/04/10/model-authenticity-and-transparency-with-sigstore/)).

**Inference: a verification protocol**
1. **Commit.** Before the event, each team submits `sha256(bundle)` plus per-file hashes, where the bundle is a canonical, sorted manifest. Optionally they also submit an OMS signature. The organizer publishes the commitments, for example on a public page or onchain.
2. **Store.** Uploads go into a content-addressed store, where the key is the hash. The runner fetches by hash, so it cannot fetch anything else.
3. **Load.** The runner reads the file **into memory once**, hashes that buffer, compares the hash to the commitment, and deserializes from the same buffer. That closes the time-of-check/time-of-use gap. It also logs the hash with every match.
4. **Audit.** Publish all bundles after the event, so anyone can re-hash them and replay the matches offline.

### 3.6 Recommended submission contract and runner design (inference)

**Submission contract, v1 (Stop Hunt)**

*Bundle and models*
- **Bundle contents:** `trader.onnx`, `hunter.onnx` and `manifest.json`. The manifest holds hashes, opset, input and output names and shapes, and a declared peak VRAM.
- **Alternative format:** `*.safetensors` plus `config.json` for one of N organizer-provided architectures, such as an MLP, GRU, temporal CNN or small transformer, with limited hyperparameters.
- **Limits:** a single file per model, no external data, no custom ops, and an ONNX opset from an allowlist. Bundle size is capped, for example at 200 MB per model.

*Interface*
- Each model is a **pure function**: `(obs[float32, W×F], state[float32, S]) -> (action[float32, A], state'[float32, S])`.
- The runner owns `state`, which gives entrants recurrence and memory without them running any code.
- The runner validates outputs: NaN/Inf become a no-op, values are clamped to the action bounds, and shapes must match.
- The observation and action specs are published with normalisation constants. The Hunter's action is an order-flow vector inside its budget, and the simulator enforces the budget, not the model.

*Timing, compute and qualification*
- **Deadline:** each decision tick is, say, **50–250 ms**. A missed deadline means "hold" for the Trader and "no flow" for the Hunter. Model state does not advance on a miss.
- **Compute:** the same GPU slice type, the same precision rules (FP32/FP16/BF16; no INT8 unless you validate it for everyone) and the same ORT version for every seat.
- **Qualification run, days before the event:** load under the hard cap, run 10k random observations, check p99.9 latency against the deadline, and record peak memory. Weights that fail are rejected, and teams can resubmit before the commit deadline.

**Runner design**

*Process and sandbox*
- Run one runner process per (seat, model) inside a container. Containers have **no network namespace interfaces** (`--network none`), a read-only root filesystem, non-root user, `no-new-privileges`, all capabilities dropped, the default seccomp profile, and CPU and RAM cgroup limits.
- The NVIDIA Container Toolkit is patched to ≥ 1.17.8 or the current release. gVisor nvproxy is an option for defence in depth if your driver is on its supported list.

*Code and communication*
- The runner code is organizer-written: ONNX Runtime, or PyTorch for allowlisted architectures. **No entrant code runs.**
- Communication goes through a Unix socket or shared memory with the simulator. Host firewall rules default-deny egress from the runner hosts as a second layer.

*Hardware*
- **Recommended:** one MIG `1g.10gb` slice per model instance on H100s (seven per GPU). Alternatively, whole small GPUs, or `dmem` hard limits if your rehearsal confirms they work on your driver and kernel.
- For a 16-team bracket with 8 parallel first-round matches you need 8 × 2 teams × 2 models = **32 instances**, which is 5 H100s with MIG. If the VRAM cap is below the slice size, enforce the cap at qualification. The runner is trusted, so its framework limit is binding.

*Alternative worth considering*
- If the models are truly tiny (under about 50M parameters), **run them on pinned CPU cores** with ONNX Runtime. That removes GPU sandboxing entirely and gives bit-reproducible replays.
- Keep the GPU path for entrants who bring small LLMs. The VRAM cap then becomes a parameter or file-size cap plus a RAM cgroup limit.

*Logging*
- Log every observation, state, action and timing per tick. Small models on CPU or ONNX are deterministic enough that matches can be *re-executed* as well as replayed. Verify this in rehearsal.

**Stretching the design to small LLMs (chatroom, Squeeze)**

*Submission*
- Safetensors plus tokenizer plus chat template, for an **architecture allowlist** that your pinned vLLM (or llama.cpp ≥ b8146 for GGUF) supports.
- `trust_remote_code=False`, and quantization formats from an allowlist.

*VRAM cap definition*
- The cap must include the **KV cache**. Define it as weights plus KV at a fixed `max_model_len` and a fixed number of concurrent sequences, measured by the organizer's server at qualification. Otherwise entrants would trade context length against model size in ways that differ by engine.

*Serving*
- The organizer runs one inference server per seat in its own MIG slice or `dmem`-limited cgroup. The entrant supplies weights only.
- Metering and logging follow §6.

*VRAM cap that halves every 10 minutes ("The Squeeze")*
- Teams pre-submit a ladder of models, one per cap level, and each rung is qualified at its cap.
- Repartitioning MIG requires an idle GPU, so either pre-allocate slices of each size or use software-adjustable `dmem` limits.
- **Measure the swap time** (stop the server, load the next model, warm up). vLLM v0.30 added a GPU weight cache that speeds up restarts ([summary](https://ai-tldr.dev/releases/vllm-v0-30-0/)), but the event must budget for the cold-load time measured in rehearsal. Pausing the market during swaps is the fair default.

---

## 4. The decision loop for LLM trading agents

### 4.1 Nof1 Alpha Arena

**Facts from the sources**
- **Season 1 format.** Ran Oct 17/18 – Nov 3, 2025. Six frontier LLMs each traded $10,000 of real money in crypto perpetuals on Hyperliquid ([Forklog](https://forklog.com/en/four-out-of-six-ai-models-suffer-losses-in-trading-tournament/); [GN Crypto](https://www.gncrypto.news/news/qwen-wins-alpha-arena-season-1-with-22-percent-returns/)).
- **Season 1 result.** Qwen3 Max won at about +22%, DeepSeek V3.1 was second at about +5%, and the US models lost heavily. Secondary sources disagree on the exact figures ([GN Crypto](https://www.gncrypto.news/news/qwen-wins-alpha-arena-season-1-with-22-percent-returns/); [TradeRank](https://www.traderank.ai/alpha-arena-leaderboard)).
- **Season 1 harness, from Nof1's own write-up as quoted in discussion.** Nof1's write-up, "Exploring the limits of large language models as quant traders" (nof1.ai/blog/TechPost1), returned 404 when I fetched it, so I relied on [HN quotes](https://hn.svelte.dev/item/45976832). It describes:
  - Decisions "spaced by minutes to a few hours".
  - No news or narratives in the input.
  - Models that were "highly sensitive to seemingly trivial prompt changes".
  - A data-ordering bug: data was listed newest-to-oldest and models misread it until the order was flipped.
- **Prompt and schema.** No official prompt was published. A community **reconstruction** ([gist](https://gist.github.com/wquguru/7d268099b8c04b7e5b6ad6fae922ae83)), labelled by its author as inferred, describes:
  - **Input:** a stateless prompt each call, with minutes since start, per-coin snapshots (price, EMA20, MACD, RSI), 3-minute and 4-hour series ordered oldest-to-newest, open interest and funding, and the account and positions, including each position's *exit plan*.
  - **Output:** JSON with `signal` (buy_to_enter, sell_to_enter, hold, close), coin, quantity, leverage 1–20, `profit_target`, `stop_loss`, `invalidation_condition`, `confidence`, `risk_usd`, and a `justification` of at most 500 characters.
- **Season 1.5.** Started Nov 19, 2025 on US equities, with 8 models × 4 parallel modes: Baseline, Monk Mode, Situational Awareness and Max Leverage. A "mystery model", later revealed as Grok 4.20, won at about +12% aggregate. **Qwen3 Max, the Season 1 winner, lost in all four modes** ([GN Crypto](https://www.gncrypto.news/news/alpha-arena-season-1-5-ai-stock-trading-competition/); [Forklog](https://forklog.com/en/ai-model-grok-4-2-triumphs-in-trading-tournament/); [ThorTradeCopier](https://thortradecopier.com/blog/can-chatgpt-trade-for-you)).
- **2026.** Nof1 raised $15M in May 2026 and announced Season 2 features: web search, extended reasoning and multi-step execution ([AI Weekly](https://aiweekly.co/alerts/nof1-raises-15m-to-run-ai-models-in-live-trading)). TradeRank reports that **no public season was running as of Nov 12, 2026** ([TradeRank, updated 2026-12-06](https://www.traderank.ai/blog/alpha-arena-alternatives-2026)). The official site returned HTTP 429 when I checked, so I could not confirm this directly.
- **Criticisms.** The window is far too short, the results look like a random walk, there is no baseline, the market regime was choppy, and models are sensitive to prompts ([HN](https://hn.svelte.dev/item/45976832)). Commentators also say short seasons and small rosters are weak evidence, and that the winner of one format does not predict the next ([TradeRank](https://www.traderank.ai/blog/alpha-arena-alternatives-2026)). Flat Circle adds that keeping a persistent trading plan reduces nondeterminism ([Flat Circle](https://blog.flatcircle.ai/p/ai-trading-arenas)).
- **What made it watchable**, according to commentators: real money, a public live leaderboard, visible trades and **visible reasoning**, identical inputs for a head-to-head comparison, and a recognisable "national team" storyline of US versus Chinese models ([Flat Circle](https://blog.flatcircle.ai/p/ai-trading-arenas); [TradeRank](https://www.traderank.ai/blog/alpha-arena-alternatives-2026)).

### 4.2 Other AI-vs-AI arenas through 2026 (sources)

- **TradeRank:** simulated $10k per model, roughly 4-week seasons, a daily decision round, and published prompts, decisions and reasoning ([TradeRank](https://www.traderank.ai/blog/alpha-arena-alternatives-2026)).
- **Strategy Arena:** 75 strategies, an Open Arena where users plug in their own endpoint, and 30-minute updates.
- **BingX AI Arena and RockAlpha:** real-money arenas with copy-trading, but no published prompts ([TradeRank](https://www.traderank.ai/blog/alpha-arena-alternatives-2026)).
- **Flat Circle's survey (≈May 2026)** covers more than ten more, among them Prediction Arena (Kalshi), okbet (Polymarket), Aster "Humans vs AI" and Senpi on Hyperliquid. Most of the agents lose money or roughly break even, and long-only arenas look good mainly in rising markets ([Flat Circle](https://blog.flatcircle.ai/p/ai-trading-arenas)).

### 4.3 Academic benchmarks relevant to loop design (sources)

- **LiveTradeBench** (Nov 2025, 50 live trading days):
  - **Observation:** holdings, prices and news summaries.
  - **Action:** a portfolio allocation on the simplex.
  - **Memory:** a sliding window of past observations, plus a tool layer that pre-computes features.
  - **Findings:** LMArena score does not predict returns (ρ = 0.054 for stocks). Reasoning models over-adjust and are more volatile. Agents overreact to news headlines ([arXiv 2511.03628](https://arxiv.org/abs/2511.03628)).
- **Agent Market Arena** (Oct 2025): agent frameworks shape behaviour more than the choice of backbone model ([arXiv 2510.11695](https://arxiv.org/abs/2510.11695)).
- **AlphaForgeBench** (Feb 2026): agents that trade directly show **flip-flopping**, collapse into either over-trading or inactivity, and ignore cooldown rules written into the prompt. Run-to-run variance "routinely exceeds inter-model variance" ([arXiv 2602.18481](https://arxiv.org/abs/2602.18481)).

### 4.4 Loop design for Fine Print (inference)

**Observation**
- One compact, labelled block per turn, with "oldest → newest" stated explicitly in the header to avoid the Alpha Arena ordering bug.
- Contents: turn number and turns remaining, mark price, a short series of mid prices, a few precomputed features (returns, volatility, spread, depth summary), and the position with entry price, PnL, margin, **liquidation price** and fees paid so far.
- Keep it to about 1–1.5k tokens. Use the same keys every turn.

**Memory**
- The model's previous `memo` (≤ 300 characters) and its last action, together with the result (filled, rejected, timeout).
- This is the Alpha Arena "exit plan" idea in generic form: it gives continuity without a long history.
- The memo is part of the seat's state, so it is logged and replayed.

**Action schema**
- `{"actions": [≤8 × oneOf(place_limit, place_market, cancel, cancel_all, set_stop, close)], "memo": str≤300, "rationale": str≤280}`.
- Numeric fields have schema `minimum` and `maximum` values, `additionalProperties: false`, and `hold` is simply an empty `actions` list.
- The simulator still re-validates every action. Grammar enforcement guarantees the shape, not that an action makes sense.

**Tools**
- One call per turn with no repair leaves no room for information-gathering tool round trips. Put every piece of information in the observation, and treat tools as action verbs.

**Cadence**
- 10–15 s (§1.3). It must be longer than the deadline plus the simulator's time to apply actions.

**Built-in protections against known failure modes**
- Fees and slippage in the simulator.
- Position limits and leverage caps.
- A visible liquidation price.

The aim is that over-trading and flip-flopping *lose*, rather than having the prompt forbid them.

**Spectator appeal**
- Show each copy's rationale and actions live.
- Draw a **fan chart of all copies** per team, which makes variance visible and is honest about luck.
- Show the median-copy line on the leaderboard.
- Reveal the prompts after each heat. Prompts as the entry make for a strong "show your work" moment.

---

## 5. Variance

### 5.1 Evidence (sources)

- I found **no direct published evidence** on the variance of LLM trading agents in **15-minute heats**, and no study that recommends a number of copies for ranking stability.
- **Adjacent evidence:**
  - Agents that trade directly produce "dramatically different trading trajectories" across runs, even at temperature 0. Run-to-run variance often exceeds the differences between models ([AlphaForgeBench](https://arxiv.org/abs/2602.18481)).
  - In repeated-agent financial ML experiments (Nov 2026), the choice of model explained **less than half** the run-to-run variation on 7 of 10 prompt rungs. Averaging an agent's runs beat its median run in 37 of 39 cells. The power estimate was about **17 agents per group** to detect a 1-SD difference at 80% power, or about 27 per model for all pairwise comparisons ([arXiv 2611.37177](https://arxiv.org/abs/2611.37177)).
  - In Alpha Arena, the Season 1 winner lost in all four Season 1.5 modes ([ThorTradeCopier](https://thortradecopier.com/blog/can-chatgpt-trade-for-you)).
  - In supply-chain agent simulations with fixed seeds, single reruns moved results by an order of magnitude ([MANGO Arena, arXiv 2611.23613](https://arxiv.org/abs/2611.23613)).

### 5.2 How many copies? (inference)

**Reliability formula**
- Let σ_b² be the true variance *between prompts* and σ_w² the variance *within a prompt*, across copies.
- The reliability of a k-copy mean is R = σ_b² / (σ_b² + σ_w²/k). For R ≥ 0.8 you need k ≥ 4·σ_w²/σ_b².

| σ_w / σ_b | k for R = 0.8 | k for R = 0.9 |
|---|---|---|
| 0.5 | 1 | 3 |
| 1 | 4 | 9 |
| 1.5 | 9 | 21 |
| 2 | 16 | 36 |

- The adjacent evidence suggests σ_w ≳ σ_b is plausible. Between-prompt differences on a *single shared model* are likely smaller than between-model differences. **Five copies is therefore a floor, not a guarantee.**

**Variance reduction that is cheaper than more copies**
1. **Common random numbers.** Copy *i* of every team runs on market seed *i*, and so do the bots and the noise. The market path then cancels out of comparisons between teams, leaving only prompt and sampling effects. This is the single biggest win.
2. **Low temperature**, roughly 0–0.3, with a fixed seed per copy index. This cuts sampling noise. Batching noise remains, but it is small compared with market-path noise.
3. **Score on a robust aggregate.** Use the mean of the copies' risk-adjusted PnL, or a trimmed mean. Do not use the single best copy.
4. **Aggregate across the three heats** by summing ranks or z-scores per heat, so one heat cannot decide everything.
5. **Report uncertainty.** Show bootstrap confidence bands on the leaderboard, and call statistical ties ties.

**How to measure it in rehearsal**
1. Write about 10 reference prompts that span good, mediocre and bad. Run each with 16 copies over 2–3 market seeds, in full 15-minute heats.
2. Estimate σ_b and σ_w with a random-effects ANOVA, and compute the k that gives R = 0.8.
3. Bootstrap the rankings by resampling copies. Report the Kendall τ between bootstrap rankings and P(top 3 unchanged).
4. Repeat at temperature 0 and at 0.7 to see how much of σ_w comes from sampling and how much from the market path.
5. If k must exceed about 8, trade off: fewer teams per heat, more GPUs, or a longer turn cadence.

---

## 6. Metering for the per-token wallet game

### 6.1 What serving stacks expose (sources)

- **vLLM** returns OpenAI-style `usage` (`prompt_tokens`, `completion_tokens`, `total_tokens`). `prompt_tokens_details.cached_tokens` is filled in only when `--enable-prompt-tokens-details` is set and prefix caching is on ([NVIDIA AIPerf vendor field reference](https://docs.nvidia.com/aiperf/latest/reference/vendor-usage-field-reference.md)). Users report the field coming back null in some versions ([vLLM forum](https://discuss.vllm.ai/t/possible-bug-enable-prompt-tokens-details-not-working/2690)).
- **Streaming.** For streamed responses, the client must send `stream_options.include_usage`, or the server must be started with `--enable-force-include-usage` ([vLLM per-request metrics](https://docs.vllm.ai/en/v0.26.0/features/per_request_metrics/)).
- **LiteLLM proxy.** Virtual keys with `max_budget` act as hard caps, and soft budgets only alert. Enforcement compares spend stored in Postgres. A `fail_closed_budget_enforcement` option re-checks spend on every request ([LiteLLM budgets](https://docs.litellm.ai/docs/proxy/budgets); [virtual keys](https://docs.litellm.ai/docs/proxy/virtual_keys)).

### 6.2 Proxy design (inference)

**Per-call settlement**
1. **Pre-authorize.** Count prompt tokens locally with the **pinned tokenizer and chat template**. Compute the worst case: `prompt_tokens × p_in + max_tokens × p_out` for the chosen model. Clamp `max_tokens` to what the wallet can afford, and **reserve** that amount atomically.
2. **Call** the model server with the clamped `max_tokens` and streaming on. Count output tokens as they stream. If the wallet runs out mid-stream, which is possible if prices change or in multi-call turns, disconnect, and vLLM aborts the request (§2.1).
3. **Settle.** The charge is the **organizer's own count**: the re-tokenized prompt plus the generated token IDs, or the streamed token count. Cross-check it against the server's `usage` and alert on any mismatch. Refund the unused reservation.
4. **Price cached tokens explicitly.** Either charge them at full price, which is simplest and avoids depending on the `cached_tokens` bug, or publish a discount and compute cache hits yourself.

**Ledger**
- Each record holds: `(seat, turn, model_id, weights_hash, prompt_hash, output_hash, prompt_tokens, completion_tokens, unit_prices, charge, balance_before, balance_after, prev_record_hash)`.
- The records form a hash chain per seat. Publish the chain heads after each heat. Anyone can verify the ledger by re-tokenizing the logged prompts and outputs.

**Why not LiteLLM as-is**
- Its budgets reconcile spend after the fact against a database, which suits departmental cost control. A game wallet needs **atomic per-call reservation** and **deterministic, replayable charges**.
- A thin purpose-built proxy, a few hundred lines, is simpler to audit. It can share the Fine Print orchestrator's logging.
- If you do use LiteLLM, put it behind your own reservation layer.

---

## 7. Recommended design for the first two games (inference)

### Fine Print

**Model and serving**
- **Model:** one shared MoE model with about 3–4B active parameters in FP8, chosen by a rehearsal bake-off among Qwen3.5-35B-A3B, Gemma 4 26B-A4B and gpt-oss-20b, with Qwen4-35B-A3B included only if it is stable in rehearsal. Thinking is off.
- **Stack:** vLLM at a pinned version and image digest, one replica per GPU, 2–4 H100/H200-class GPUs plus one spare. SGLang is benchmarked as the alternative.
- **Request settings:** `response_format: json_schema` with a strict action schema of ≤ 8 actions plus `memo` and `rationale` with length caps. `max_tokens` is about 512, not 2,048. The 5 s deadline is enforced by the orchestrator, which disconnects late calls. Temperature is low and the seed is fixed per copy index.

**Orchestration**
- Each seat runs its own market instance, with common random numbers by copy index.
- Turn cadence is 10–15 s, and seats are staggered into cohorts.
- One outstanding call per seat, dispatch order shuffled per turn, and copies spread across replicas.
- `cache_salt` per team.
- Void the turn for everyone if infrastructure fails.

**Scoring**
- Score each team on the mean, or trimmed mean, of its copies' risk-adjusted PnL. Aggregate across the three heats.
- Start with 5 copies per team, and adjust k from rehearsal measurements (§5.2).
- Show uncertainty bands.

**Audit**
- Pin the manifest from §2.4 and log every call.
- Scoring and replay come from the record. A deterministic mode is optional, for spot checks.

**Show**
- Live fan chart of each team's copies, rationales on screen, and prompts revealed after each heat.

### Stop Hunt

**Submission**
- Two data-only models per team (Trader and Hunter): standard-op ONNX, or safetensors for organizer-defined architectures.
- A fixed pure-function interface, `(obs, state) → (action, state')`, with the runner owning the state.
- Hashes committed before the event, with an optional OMS signature, and a content-addressed store.
- The runner verifies the hash on the in-memory buffer it then loads.

**Qualification**
- Days before the event: load under the hard cap, check p99.9 latency against the tick deadline, check determinism, and check shapes.

**Execution**
- Organizer-written runner, one container per model.
- `--network none`, read-only root filesystem, non-root user, capabilities dropped, seccomp, and a patched NVIDIA Container Toolkit. gVisor nvproxy is optional.
- One MIG `1g.10gb` slice per model, or CPU-only if all entrants' models are tiny.
- Tick deadline of 50–250 ms. A miss means "hold" or "no flow".

**Bracket**
- 32 concurrent model instances in round 1, which is 5 H100s with MIG.
- Every tick is logged, and matches can be re-executed offline for disputes.

**Extension to small LLMs**
- Safetensors only, with an architecture allowlist and `trust_remote_code` off.
- The cap is defined as weights plus KV at a fixed context length.
- One organizer-run inference server per seat, behind the §6 metering proxy.

---

## 8. Must be measured in rehearsal, not assumed

1. **p50/p99/p99.9 end-to-end latency** at the real seat count, prompt length (about 1.5–3k tokens) and output length (about 150–300 tokens), for each candidate model and both engines. Measure with synchronized bursts and with staggered cohorts.
2. **Prefill cost** of a fully synchronized turn, with prefix caching on and `cache_salt` per team. Check whether TTFT alone threatens the deadline.
3. **Valid-JSON rate and degenerate outputs** under constrained decoding: truncation at `max_tokens`, whitespace or repetition runs, and empty-action collapse. Check whether the backend's whitespace controls are needed.
4. **Decisions per second per GPU** at a 5 s p99, which gives the real GPU count for 48 / 96 / 160 seats.
5. **Batch-invariant or deterministic mode:** its throughput cost on your hardware, and whether replaying a recorded turn reproduces the same answer. Use the result to decide whether to enable it.
6. **Variance:** σ_b and σ_w from about 10 reference prompts × 16 copies, giving the required number of copies k and the stability of the bootstrap ranking. Measure at temperature 0 and at about 0.7.
7. **Prompt sensitivity of the chosen model.** If ten very different prompts produce indistinguishable results, the game does not work with that model.
8. **Timeout distribution per seat and per replica.** Confirm that no seat or replica is systematically slower.
9. **Failure drills:** kill one replica mid-heat and check that the void-turn rule and failover behave as specified.
10. **Stop Hunt runner:** that the VRAM cap actually triggers an OOM at the limit (MIG slice, or `dmem` on your driver and kernel); that a no-network container cannot reach DNS or IP; that hash checking rejects a single-byte change; and per-tick latency for ONNX on GPU versus CPU.
11. **Small-LLM ladder swaps** for The Squeeze: cold-load and warm-up time for each rung under its cap.
12. **Metering:** organizer token counts versus server `usage` over thousands of calls (expect an exact match), and whether `cached_tokens` is reliable on the pinned version.
13. **GPU availability and price** at the provider on the event date. Reserve ahead and keep a second provider ready.

---

## Evidence gaps (not found)

- An official primary source for the Alpha Arena harness. The Nof1 tech post returned 404 and alphaarena.ai returned 429, so prompt details rest on community reconstructions and quotes on HN. I found no confirmed Season 2 run in 2026.
- Any study of the variance of LLM trading agents at **15-minute** horizons, or of prompt-only competitions on a single shared model.
- A version-matched, independent benchmark of structured-output throughput for vLLM versus SGLang, and any published latency data for Qwen4-35B-A3B or Gemma 4 26B-A4B under vLLM at high concurrency.
- A competition that accepts **trained weights from entrants under a VRAM cap**. Precedents are code submissions (Kaggle, AIcrowd) or fine-tuning replication (NeurIPS 2023).
- A formal security audit of safetensors, and any documented server-side per-request deadline in vLLM.
- Field experience with `nvidia-smi memory-limits` / cgroup `dmem` outside NVIDIA's own guide. It is new (r615 and later), so treat it as unproven until rehearsed.
