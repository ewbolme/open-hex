# Open-Hex

`open-hex` is a clean-room, open-source, turn-based operational and grand-strategic World War II hex wargame built for declarative community modding and multi-agent Large Language Model (LLM) play alongside Human and traditional heuristic AI controllers.

By modeling a nation's wartime command structure as distinct, historically grounded roles (**Civilian Leadership**, **Intelligence Office**, **High Command**, and **Theater/Branch Commanders**) operating over realistic WWII economic, logistical, and multi-domain levers, pretrained LLMs can draw on historical and strategic doctrine without requiring game-specific fine-tuning.

> **Project Status:** Specification phase — the 17-cut system design is hardened in [`docs/openspec/architecture_brief.md`](docs/openspec/architecture_brief.md), and subsystem specifications/implementation are starting cut by cut with `scenario_schema`.

---

## Core v1 Goals

* **Play Modes & Deterministic Replays:** Supports Human vs. Human (local hotseat and portable file-based play-by-email), Human vs. Standard AI, Human vs. Multi-Agent LLM, and headless AI/LLM runs across two playable sides (`Allies` and `Axis`), with bit-identical action-only replay verification.
* **Bounded Command Staff Cycle Over a Swappable Tactical Seam:** Each LLM-controlled Major Power executes a bounded three-stage command cycle strictly under Fog of War over strategic and operational directives (never raw hex micromanagement in v1), while a deterministic tactical executor translates theater plans into legal map actions behind a swappable interface shared with the traditional Standard AI.
* **Multi-Domain WWII Simulation Core:** Pure integer/fixed-point Rust simulation covering:
  * **Ground & Logistics:** Terrain, seeded seasonal weather zones, Zones of Control, Fog-of-War surprise encounters, entrenchment, unit veterancy, and node-based supply over rail, road, port, depot, and Field HQ networks.
  * **Industry, Research & Production:** Four-input economy (**Raw Materials**, **Fuel/Oil**, **Manpower**, **Military Industrial Capacity**), mobilization-gated Civilian-to-Military factory conversion, resource deposit mines, hardware technology research, and unified production, reinforcement, and refit queues.
  * **Naval & Air Operations:** Port ship rosters and single-hex Task Forces, sea/amphibious transport, explicit convoy routes with naval/air raiding and escort missions, and airfield-based Air Directives (Air Superiority, Close Air Support, Interdiction, Strategic Bombing, and Recon/Naval Patrol).
  * **Diplomacy & Events:** Neutral pre-war mobilization turns, war entry, capitulation, mid-game co-belligerent breakaway nations, and declarative historical decision events.
* **Clean-Room Declarative Modding:** Scenario packs (`.openhex` / `.zip` archives or JSON/TOML folders) declare maps, orders of battle, economies, research tracks, events, command trees, and optional PNG sprite-atlas overrides over built-in procedural NATO symbols—with zero arbitrary code execution.
* **Local-First Architecture:** Headless pure-Rust simulation core compiled natively and to a single WebAssembly facade (`wasm_bridge`), paired with a TypeScript WebGL2 viewport-culled map renderer and browser client plus a TypeScript multi-agent LLM orchestrator with a local `127.0.0.1` Node launcher and HTTP proxy supporting both cloud APIs and local OpenAI-compatible servers (such as Ollama or vLLM).

---

## Documentation & Planned Licensing

* **Architecture Brief:** [`docs/openspec/architecture_brief.md`](docs/openspec/architecture_brief.md)
* **Planned Licenses:** `MIT OR Apache-2.0` for source code; `CC0-1.0` / `CC-BY-4.0` for clean-room assets.
