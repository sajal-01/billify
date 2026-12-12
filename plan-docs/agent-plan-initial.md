💭 **Reasoning:** **Researching deployment details**

### Researching deployment details · 32.0s

💡 **Plan Script:**
```javascript
const queries = [
  `Gemma 4 E2B E4B 12B 26B A4B 31B on device invoice OCR benchmark tool calling LiteRT LM memory 2026`,
  `Google AI Edge Gallery Gemma 4 function calling agent skills Android iOS desktop local model runtime`,
  `Tauri v2 mobile Android iOS native plugin LiteRT LM Rust bindings on device model download storage`,
  `Google ADK LiteRT LM Gemma local agent integration TypeScript Python Tauri mobile`,
  `WhatsApp Business Platform Cloud API message templates opt in 24 hour window billing notifications official`,
  `invoice OCR document extraction accuracy validation double entry accounting AI human review benchmark 2026`
];
const results = await rtrvr.mapLimit(queries, maxParallelTabs, async (query) => {
  const search = await rtrvr.webSearch({ query, count: 6 });
  return {
    query,
    results: (search.results || []).map(({ title, url, snippet }) => ({ title, url, snippet }))
  };
});
vars.researchSearches = results;
return {
  summary: `Searched six focused areas needed to evaluate a reliable on-device billing agent and its deployment.`,
  searches: results
};
```

**Execution trace (7 steps):**
- ✓ 🧠 `Planner` generated plan
- ✓ `rtrvr.webSearch` · 591ms
- ✓ `rtrvr.webSearch` · 829ms
- ✓ `rtrvr.webSearch` · 800ms
- ✓ `rtrvr.webSearch` · 3.4s
- ✓ `rtrvr.webSearch` · 2.0s
- ✓ `rtrvr.webSearch` · 1.0s

### Researching targeted primary docs · 63.4s

💡 **Plan Script:**
```javascript
const sources = [
  { topic: 'Gemma 4 sizes and memory', url: 'https://gemma.ai/models/gemma-4/' },
  { topic: 'LiteRT-LM APIs and platform support', url: 'https://developers.google.com/edge/litert-lm/api_overview' },
  { topic: 'LiteRT-LM ADK integration', url: 'https://adk.dev/agents/models/litert-lm/' },
  { topic: 'Google AI Edge Gallery skills', url: 'https://github.com/google-ai-edge/gallery/blob/main/skills/README.md' },
  { topic: 'Tauri mobile architecture', url: 'https://v2.tauri.app/start/prerequisites/' },
  { topic: 'WhatsApp service messages', url: 'https://developers.facebook.com/documentation/business-messaging/whatsapp/messages/send-messages' },
  { topic: 'WhatsApp templates', url: 'https://developers.facebook.com/documentation/business-messaging/whatsapp/templates/overview' },
  { topic: 'WhatsApp platform pricing', url: 'https://developers.facebook.com/docs/whatsapp/pricing/' },
  { topic: 'Invoice extraction validation research', url: 'https://doi.org/10.1145/3820755.3821480' }
];
const findings = await rtrvr.mapLimit(sources, maxParallelTabs, async ({ topic, url }) => {
  try {
    const p = await rtrvr.readPage(url);
    if (!p.ok || p.quality !== 'ok') {
      return { topic, url, quality: p.quality, finalUrl: p.finalUrl, note: p.qualityReasons?.join('; ') ?? '' };
    }
    const lines = p.tree.split('\n').map(s => s.replace(/\[[^\]]*\]/g, ' ').trim()).filter(Boolean);
    const terms = /memory|ram|GB|Android|iOS|Kotlin|Swift|C\+\+|Python|tool|function|support|invoice|accuracy|human|validation|template|24.hour|pricing|opt.in|install|mobile|offline/i;
    return {
      topic,
      url: p.finalUrl || url,
      quality: p.quality,
      excerpts: lines.filter(s => terms.test(s) && s.length > 45 && s.length < 650).slice(0, 18)
    };
  } catch (e) {
    return { topic, url, quality: 'error', note: String(e) };
  }
});
vars.primaryFindings = findings;
return {
  summary: `Read nine targeted primary and technical sources for implementation, model constraints, validation, and WhatsApp delivery.`,
  findings
};
```

**Execution trace (10 steps):**
- ✓ 🧠 `Planner` continued plan (step 2)
- ✓ `rtrvr.readPage` · 22.7s
- ✓ `rtrvr.readPage` · 22.1s
- ✓ `rtrvr.readPage` · 25.9s
- ✓ `rtrvr.readPage` · 29.5s
- ✓ `rtrvr.readPage` · 16.6s
- ✓ `rtrvr.readPage` · 37.9s
- ✓ `rtrvr.readPage` · 36.9s
- ✓ `rtrvr.readPage` · 38.1s
- ✓ `rtrvr.readPage` · 15.2s

### Fetching targeted docs · 30.6s

💭 **Reasoning:** **Extracting targeted snippets**

💡 **Plan Script:**
```javascript
const saved = await rtrvr.mapLimit([
  { id: 'r9', topic: 'ADK and LiteRT-LM' },
  { id: 'r10', topic: 'AI Edge Gallery skills' },
  { id: 'r12', topic: 'WhatsApp service messages' },
  { id: 'r13', topic: 'WhatsApp templates' },
  { id: 'r14', topic: 'WhatsApp pricing' },
  { id: 'r15', topic: 'Invoice extraction research' }
], maxParallelTabs, async ({ id, topic }) => {
  const p = await rtrvr.priorResult(id);
  const lines = String(p?.tree ?? '').split('\n').map(s => s.replace(/\[[^\]]*\]/g, ' ').trim()).filter(Boolean);
  const terms = /LiteRT|Kotlin|Python|Swift|function.call|agent|skill|sandbox|24.hour|customer service window|opt.in|template|per.message|utility|authentication|precision|false positive|abstain|human review|invoice|validation/i;
  return {
    topic,
    url: p?.finalUrl || p?.url || '',
    matches: lines.filter(s => terms.test(s) && s.length > 55 && s.length < 500).slice(0, 28)
  };
});
const queries = [
  `site:v2.tauri.app plugin mobile Kotlin Swift invoke Rust commands Android iOS permissions architecture`,
  `site:developers.google.com/edge/litert-lm Android Kotlin iOS Swift conversation function calling image input supported`,
  `site:developers.facebook.com documentation whatsapp business messaging user opt in utility templates billing notification 24 hour window`,
  `site:developers.google.com/edge/litert-lm/models/gemma-4 memory E2B E4B CPU Android peak model bundle`,
  `site:adk.dev/agents/models/litert-lm Kotlin Android support local agent limitations`
];
const searches = await rtrvr.mapLimit(queries, maxParallelTabs, async query => {
  const s = await rtrvr.webSearch({ query, count: 5 });
  return { query, results: (s.results || []).map(x => ({ title: x.title, url: x.url, snippet: x.snippet })) };
});
vars.targetedResearch = { saved, searches };
return {
  summary: `Compared primary documentation on local runtimes, agent integration, invoice validation, and compliant WhatsApp delivery.`,
  saved,
  searches
};
```

**Execution trace (6 steps):**
- ✓ 🧠 `Planner` continued plan (step 3)
- ✓ `rtrvr.webSearch` · 1.3s
- ✓ `rtrvr.webSearch` · 2.1s
- ✓ `rtrvr.webSearch` · 3.0s
- ✓ `rtrvr.webSearch` · 2.0s
- ✓ `rtrvr.webSearch` · 977ms

### Checking Tauri integration · 131.2s

💡 **Plan Script:**
```javascript
const sources = [
  { topic: `Tauri mobile native plugins`, url: `https://v2.tauri.app/develop/plugins/develop-mobile/` },
  { topic: `LiteRT-LM platform support`, url: `https://developers.google.com/edge/litert-lm/overview` },
  { topic: `LiteRT-LM Android multimodal and tools`, url: `https://developers.google.com/edge/litert-lm/android` },
  { topic: `LiteRT-LM Swift multimodal and tools`, url: `https://developers.google.com/edge/litert-lm/swift` },
  { topic: `WhatsApp service window`, url: `https://developers.facebook.com/documentation/business-messaging/whatsapp/messages/send-messages` },
  { topic: `WhatsApp opt-in`, url: `https://developers.facebook.com/documentation/business-messaging/whatsapp/get-opt-in` },
  { topic: `ADK LiteRT-LM model host`, url: `https://adk.dev/agents/models/litert-lm/index.md` }
];
const findings = await rtrvr.mapLimit(sources, maxParallelTabs, async ({ topic, url }) => {
  try {
    const p = await rtrvr.readPage({ url, render: 'never', unlocker: false });
    if (!p.ok || p.quality !== 'ok') {
      return { topic, url: p.finalUrl || url, quality: p.quality, reason: (p.qualityReasons || []).join('; ') };
    }
    const lines = p.tree.split('\n').map(s => s.replace(/\[[^\]]*\]/g, ' ').trim()).filter(Boolean);
    const terms = /Kotlin|Swift|Android|iOS|plugin|Rust|vision|multimodal|image|function.call|tool use|early preview|stable|24.hour|customer service window|opt.in|consent|Python|LiteRT/i;
    return {
      topic,
      url: p.finalUrl || url,
      quality: p.quality,
      excerpts: lines.filter(s => terms.test(s) && s.length > 50 && s.length < 520).slice(0, 16)
    };
  } catch (error) {
    return { topic, url, quality: `error`, reason: String(error) };
  }
});
vars.finalSourceFindings = findings;
return {
  summary: `Checked seven implementation and messaging references; retained concise source excerpts for the architecture recommendation.`,
  findings
};
```

**Execution trace (9 steps):**
- ✓ 🧠 `Planner` continued plan (step 4)
- ✓ `rtrvr.readPage` · 18.4s
- ✓ `rtrvr.readPage` · 18.0s
- ✓ `rtrvr.readPage` · 18.6s
- ✓ `rtrvr.readPage` · 11.0s
- ✓ `rtrvr.readPage` · 30.4s
- ✓ `rtrvr.readPage` · 17.7s
- ✓ `rtrvr.readPage` · 856ms
- ✓ 🧠 `Planner` reviewed result

**Artifacts:**
- **Summary:** Checked seven implementation and messaging references; retained concise source excerpts for the architecture recommendation.
```json
{
  "findings": [
    {
      "topic": "Tauri mobile native plugins",
      "url": "https://v2.tauri.app/develop/plugins/develop-mobile/",
      "quality": "ok",
      "excerpts": [
        "Plugins can run native mobile code written in Kotlin (or Java) and Swift. The default plugin template includes an Android library project using Kotlin and a Swift package including an example mobile command showing how to trigger its execution from Rust code.",
        "If you have an existing plugin and would like to add Android or iOS capabilities to it, you can use",
        "The default plugin template splits the plugin’s implementation into two separate modules:",
        "(16 items; all of them are in task details)"
      ]
    },
    {
      "topic": "LiteRT-LM platform support",
      "url": "https://developers.google.com/edge/litert-lm/overview",
      "quality": "ok",
      "excerpts": [
        "orchestration layer to run LLMs with LiteRT, engineered for",
        "Cross-Platform Support: Run on Android, iOS, Web, Desktop, and IoT (e.g. Raspberry Pi).",
        "Multi-Modality: Build with LLMs and embedding models that have vision and audio support.",
        "(16 items; all of them are in task details)"
      ]
    },
    {
      "topic": "LiteRT-LM Android multimodal and tools",
      "url": "https://developers.google.com/edge/litert-lm/android",
      "quality": "ok",
      "excerpts": [
        "Here is a sample terminal chat app built with the Kotlin API:",
        "val engineConfig = EngineConfig(modelPath = \"/path/to/model.litertlm\")",
        "bazel run -c opt //kotlin/java/com/google/ai/edge/litertlm/example:main -- <abs_model_path>",
        "(16 items; all of them are in task details)"
      ]
    },
    "(7 items; all of them are in task details)"
  ]
}
```

**Result:**
## Recommendation

**Use Gemma 4 E4B instruction-tuned as the single primary on-device model, running through LiteRT-LM—but do not let any model post accounting entries without deterministic checks.** Build the agent's workflow and permissions in your Tauri/Rust core, with native LiteRT-LM adapters for Android (Kotlin), iOS (Swift), and supported desktop platforms. Use a cloud Gemini model only for eligible cases that fail validation, need more complex interpretation, or are explicitly escalated. This is a *90% local / 10% cloud target to measure*, not a ratio to enforce by routing every tenth task.

The important qualification is that **no current small on-device model has evidence of near-100% correctness on your invoices and accounting workflows**. Google's published document benchmark is not an invoice-posting accuracy guarantee. The way to approach that requirement is to make the *completed accounting operation* reliable: model proposals, source evidence, exact arithmetic and ledger invariants, abstention, and human approval when ambiguity remains. Do not use a model's own confidence number as authorization to post.

### Why E4B, and where it will not fit

Google positions Gemma 4 E2B and E4B for mobile/edge and currently lists both as supported by LiteRT-LM. E4B is the better **primary accuracy candidate**: on Google's model-card benchmarks it exceeds E2B on agentic Tau2 (42.2% versus 24.5%) and document-oriented OmniDocBench 1.5 (average edit distance **0.181 versus 0.290**, lower is better). Neither metric establishes accounting correctness. The published LiteRT-LM bundle is **3.65 GB for E4B versus 2.58 GB for E2B**. On the cited S26 Ultra benchmark, E4B GPU decoding is 22 tokens/s and E2B 52 tokens/s; these are measurements on a high-end phone, **not** a promise for an ordinary business handset. Reported peak CPU-memory columns also do not equal the app's total storage or whole-process memory requirement. [Gemma 4 model card](https://gemma.ai/models/gemma-4/model-card/) · [LiteRT-LM Gemma 4 support and device measurements](https://developers.google.com/edge/litert-lm/models/gemma-4)

For a low-end or storage-constrained device, **do not silently substitute E2B and claim the same quality**. Offer a clearly labelled reduced-capability mode: deterministic bookkeeping and manual invoice review; optionally E2B for drafting/triage after it passes a separate evaluation. If E4B cannot load safely alongside your app, do not run autonomous document posting there. The install flow should check free storage, RAM, supported acceleration, thermals and a real inference benchmark *before* offering the model download; download a pinned, checksummed model after account creation and AI-feature consent, with pause/resume and rollback. Measure cold start, battery, thermal throttling and p95 end-to-end task time on the actual Android, Windows and iOS hardware your customers use. [Model bundles and platform guides](https://gemma.ai/deployment/litert/) · [LiteRT-LM overview](https://developers.google.com/edge/litert-lm/overview)

### The agent design

1. **Keep accounting as a typed transaction system, not UI automation.** React is the interface; Rust owns a versioned task state machine, SQLite/local encrypted work queue and audit log, permission checks, and typed commands such as `propose_invoice`, `match_vendor`, `validate_totals`, `request_review`, `commit_entry`, and `prepare_status_update`. Both the human UI and the agent call the *same* domain-service methods. Each write requires a transaction, idempotency key and recorded source/document version. Give the model no arbitrary SQL, filesystem, payment or WhatsApp-send tool.
2. **Use native inference rather than assuming a React web model can read bill images.** Tauri mobile plugins can invoke Kotlin and Swift implementations from Rust; LiteRT-LM exposes native multimodal and function-calling APIs. Its Web SDK currently supports text in/out on WebGPU, **not image/audio attachments**, so it is not the primary invoice-image path. Keep shared tool schemas and workflow policy in Rust, with thin native inference bridges. [Tauri mobile plugins](https://v2.tauri.app/develop/plugins/develop-mobile/) · [LiteRT-LM API overview](https://developers.google.com/edge/litert-lm/api_overview) · [Android](https://developers.google.com/edge/litert-lm/android) · [Swift](https://developers.google.com/edge/litert-lm/swift)
3. **For an uploaded bill:** preserve the original and hash it; detect page quality/rotation; extract text plus image crops; have E4B propose a *schema-bound* invoice record with page/region evidence for every important field. Normalize supplier identity, invoice number/date, currency, tax IDs, line items, tax rates, discounts, totals and payment terms in code. Recompute line totals and taxes using decimal arithmetic, detect duplicates and conflicting vendor/bank details, and compare the proposal to the source. Route unresolved or inconsistent fields to review. Only a validated and appropriately approved proposal becomes a ledger transaction. Keep an immutable link from entry to original, extraction version, corrections and approver.
4. **Route by policy, then outcome.** Local: routine extraction, categorization suggestions, reconciliation suggestions, drafting and status queries. Cloud-eligible: difficult layouts, illegible images or complex explanations *only if the customer permits that data to leave the device*. Failures involving restricted documents stay local and go to a human; cloud is not an automatic privacy override. Bound attempts to one escalation, and never retry a tool that may already have committed a transaction. Log local completion, cloud escalation, human deferral and validated success separately. Google's hybrid-routing guide describes a privacy gate and validation cascade, but its example is illustrative rather than a billing-product implementation. [Hybrid-routing patterns](https://gemma.ai/deployment/hybrid-routing/)
5. **WhatsApp is an output channel, not the ledger.** Generate a minimal status payload from committed state (for example, invoice received, needs review, posted), place it in an outbox with an idempotency key, and send through your server's official WhatsApp Business Platform integration. A wholly offline device cannot deliver a WhatsApp API message; queue it and show pending/sent/failed based on API receipts. Obtain recipient opt-in and handle approved templates outside the customer-service window; do not let the model decide consent or send directly. Recheck Meta's current pricing for the intended country and message category before setting commercial assumptions. [Service-message window](https://developers.facebook.com/documentation/business-messaging/whatsapp/messages/send-messages) · [Template fundamentals](https://developers.facebook.com/documentation/business-messaging/whatsapp/templates/overview) · [Pricing](https://developers.facebook.com/documentation/business-messaging/whatsapp/pricing)

### Framework choice among the repositories

**Do not embed a general-purpose server agent framework as the on-device accounting authority.** Of the frameworks you supplied, **Google ADK is the best reference for an agent framework**, because it has a documented LiteRT-LM model integration and Kotlin support; use it to prototype tool behavior and evaluate workflows, and consider it for the server-side Gemini escalation service. It is **not evidence that one ADK runtime will drop unchanged into Tauri's Rust, Kotlin, Swift and desktop targets**. The production cross-platform core should be your small Rust workflow engine with constrained tools and explicit state transitions. [ADK LiteRT-LM integration](https://adk.dev/agents/models/litert-lm/) · [ADK](https://adk.dev/)

Mastra and VoltAgent are strong TypeScript **server** frameworks, Genkit offers production-oriented JS/Go SDKs and server flows, DSPy is useful for offline prompt/evaluation optimization in Python, and Agno targets Python services. None removes the native mobile inference bridge or the need for accounting-domain validation; choosing by GitHub stars would answer the wrong question. [Mastra](https://github.com/mastra-ai/mastra) · [VoltAgent](https://github.com/voltagent/voltagent/) · [Genkit](https://github.com/genkit-ai/genkit) · [DSPy](https://dspy.ai/current/) · [Agno](https://github.com/agno-agi/agno)

### Should the other Gemma models join the pipeline?

- **FunctionGemma:** potentially useful *later* as a small, fine-tuned intent-to-tool router for a tightly defined set of actions. It is based on Gemma 3 270M and Google's description specifically anticipates further training for consistent local actions. It does **not** read invoice images or replace E4B's interpretation. Add it only if measured routing latency/cost improves without increasing wrong-tool calls. [FunctionGemma](https://gemma.ai/models/functiongemma/)
- **EmbeddingGemma / EmbeddingGemma 2:** useful for local retrieval of supplier records, product aliases, policy documents and previous corrections. Embeddings return candidates, not verified supplier identity or posting decisions; exact IDs, tax identifiers and bank details must be matched deterministically. The observed EmbeddingGemma 2 page describes multimodal retrieval but adds another model download and memory cost: benchmark whether it actually beats indexed text/database search for your workload first. [EmbeddingGemma](https://gemma.ai/models/embeddinggemma/)
- **PaliGemma:** a vision-language specialist, but its pretrained variants require task tuning for useful results. Do not add it to an MVP merely because invoices are images: first compare E4B's native image extraction against a tuned PaliGemma pipeline on your actual bills, including end-to-end error and device cost. [PaliGemma](https://gemma.ai/models/paligemma/)
- **Gemma 3n:** a viable alternative experiment for memory-constrained multimodal devices, with parameter caching and conditional loading, but **not an automatic companion** to E4B. Running two general multimodal models consumes storage and complicates testing. Evaluate it as a separate fallback tier against E2B and E4B on the same invoices; only ship a tier whose *allowed tasks* meet your measured quality bar. [Gemma 3n](https://gemma.ai/models/gemma-3n/)
- **Default MVP pipeline:** deterministic lookup/OCR preprocessing where useful → E4B vision + structured proposal → code validation → approved transaction. Add an embedding model or specialized router only after an ablation shows a material gain in verified success per joule, byte and second.

### How to establish the quality bar before release

Build a consented, de-identified and independently double-checked test set reflecting Indian suppliers, GST/tax formats and exceptions, languages, low-light phone photos, multi-page bills, duplicates, credit notes and adversarial/ambiguous cases. Split by supplier and layout so near-duplicate templates cannot leak from tuning into evaluation. Score **field exactness, tax/total arithmetic, duplicate detection, wrong-vendor/wrong-bank rate, unauthorized-post rate, abstention, human-review rate, and complete task success**—not just OCR similarity or model benchmarks. Require *zero observed unauthorized postings* in a substantial shadow-mode trial, then staged rollout with rollback; that observation is not a mathematical guarantee of zero future errors. Set a stringent target for automatically posted entries and permit the agent to abstain frequently where necessary. Measure the 90/10 split **among eligible completed tasks**, with human deferrals reported separately: otherwise routing hard invoices to people can make the cloud percentage look good while hiding failure.

**Build order:** (1) typed accounting API and audit trail; (2) a 100–300-document evaluation prototype comparing E4B/E2B/3n on real devices; (3) native LiteRT-LM bridge and downloadable E4B bundle; (4) validated invoice proposal and review workflow; (5) privacy-gated Gemini escalation; (6) transactional WhatsApp outbox. Treat every model selection above as a recommendation to test, not an asserted near-100% invoice-accuracy finding.