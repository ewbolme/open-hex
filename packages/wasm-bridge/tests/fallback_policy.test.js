/**
 * The ready policy `@open-hex/wasm-bridge/fallback-policy` over its transport module (design
 * §2.5.3; G-10).
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { InstanceDeadError } from "@open-hex/wasm-bridge";
import { createStandardAiFallbackPolicy } from "@open-hex/wasm-bridge/fallback-policy";
import {
  LOAD_REQUEST,
  MINI_ARCHIVE,
  rawOutcome,
  sendRequest,
  startMiniMatch,
  trapOnce
} from "./bridge_fixtures.js";

/** Scope of Britain's first turn, as the bridge names it. */
const BRITISH_TURN = { side_id: "allies", major_power_id: "uk", turn: 1 };

/** The same scope, as the orchestrator names it. */
const SEAM_SCOPE = { sideId: "allies", majorPowerId: "uk", turn: 1 };

/** Standing orders that a High Command gave, as the orchestrator hands them to the policy. */
const STANDING_ORDERS = {
  ...BRITISH_TURN,
  source: "high_command",
  fallback_reason: null,
  national_intent: "Take Berlin.",
  theater_directives: [
    {
      theater_command_id: "uk_theater_west",
      posture_guidance: "offensive",
      priority: 1,
      objectives_summary: "Advance to (7, 1).",
      constraints: []
    }
  ]
};

/** Result of the strategic planner whose directive planner failed. */
const STRATEGIC_PLAN_WITHOUT_ORDERS = {
  actions: [
    { domain: "economy", action: { kind: "invest_research", tech_track_id: "armor", ic_spend: 2 } }
  ],
  standing_orders: null,
  planner_error: { code: "ENGINE_ERROR", message: "No directives." },
  prior_standing_orders_used: false
};

/** Result of the theater planner when it has no plan. */
const NO_THEATER_PLAN = {
  plan: null,
  garrison_actions_applied: 0,
  garrison_actions_refused: 0,
  planner_error: { code: "ENGINE_ERROR", message: "No plan." },
  match_ended: false,
  prior_standing_orders_used: false
};

/** What the policy returns when the executor shall hold the theater. */
const HOLD_THEATER = {
  ok: true,
  value: { kind: "policy_mode", plan: null, fallbackMode: "hold", priorPlan: null }
};

/** The caller's trivial policy, with answers that no planner gives. */
const TRIVIAL_POLICY = {
  policyId: "trivial",
  theaterFallbackMode: "hold",
  /** Gives directives of its own and no action. */
  async resolveStrategicFallback() {
    return {
      ok: true,
      value: {
        additionalStage2Actions: [],
        standingDirectives: { ...STANDING_ORDERS, national_intent: "The trivial policy holds." }
      }
    };
  },
  /** Repeats a prior plan, which the ready policy never does by itself. */
  async resolveTheaterFallbackPlan({ priorPlan }) {
    return {
      ok: true,
      value: { kind: "policy_mode", plan: null, fallbackMode: "repeat_prior_plan", priorPlan }
    };
  }
};

/** The two calls of the seam with the input that the orchestrator gives, and the planner behind each. */
const SEAM_CALLS = {
  resolveStrategicFallback: {
    input: { ...SEAM_SCOPE, strategicBank: { active_standing_directives: STANDING_ORDERS } },
    planner: "plan_strategic_fallback"
  },
  resolveTheaterFallbackPlan: {
    input: {
      ...SEAM_SCOPE,
      theaterCommandId: "uk_theater_west",
      roleId: "theater_west",
      matchSeed: "0000000000000001",
      standingDirectives: STANDING_ORDERS,
      priorPlan: { operational: null, air: null, naval: null }
    },
    planner: "plan_theater_fallback"
  }
};

/** Starts a match and makes the ready policy, with one handle given out unless told otherwise. */
async function startWithPolicy({ givesHandle = true } = {}) {
  const match = await startMiniMatch();
  const transportModule = match.runtime.createTransportModule();
  if (givesHandle) {
    await transportModule.initWasm();
  }
  const policy = createStandardAiFallbackPolicy({
    transportModule,
    trivialPolicy: TRIVIAL_POLICY
  });
  return { ...match, transportModule, policy };
}

/** Makes one planner give `answer` in the module's place. */
function answerPlanner(boundary, planner, answer) {
  boundary.onCall = ({ rawName }) => (rawName === planner ? rawOutcome(answer) : undefined);
}

/** Calls one method of the seam with its usual input. */
function resolveWith(policy, seamCall) {
  return policy[seamCall](SEAM_CALLS[seamCall].input);
}

/** Lists the raw calls of the two planners. */
function plannerCalls(boundary) {
  const planners = Object.values(SEAM_CALLS).map(({ planner }) => planner);
  return boundary.calls.filter(({ rawName }) => planners.includes(rawName));
}

/** Design §2.5.3: the plans of the Standard AI in the orchestrator's own types. */
describe("the ready policy on a live instance", () => {
  /** The orchestrator reads both fields without a call. */
  test("is named standard_ai and lets the executor hold", async () => {
    const { policy } = await startWithPolicy();
    assert.equal(policy.policyId, "standard_ai");
    assert.equal(policy.theaterFallbackMode, "hold");
  });

  /** The strategic planner changes nothing, so the client can ask it the same question. */
  test("gives the bridge's actions and standing orders for the strategic stage", async () => {
    const { policy, instance } = await startWithPolicy();
    sendRequest(instance, { op: "begin_stage2" });
    const resolution = await resolveWith(policy, "resolveStrategicFallback");
    const plan = instance.planStrategicFallback({
      ...BRITISH_TURN,
      prior_standing_orders: STANDING_ORDERS
    });
    assert.ok(plan.actions.length > 0);
    assert.deepEqual(resolution, {
      ok: true,
      value: { additionalStage2Actions: plan.actions, standingDirectives: plan.standing_orders }
    });
  });

  /** The bridge keeps the result of a theater, so the client reads the same plan again. */
  test("gives the bridge's plan for a theater", async () => {
    const { policy, instance } = await startWithPolicy();
    const resolution = await resolveWith(policy, "resolveTheaterFallbackPlan");
    const { plan } = instance.planTheaterFallback({
      ...BRITISH_TURN,
      theater_command_id: "uk_theater_west"
    });
    assert.notEqual(plan, null);
    assert.deepEqual(resolution, { ok: true, value: { kind: "generated_plan", plan } });
  });

  /** Design §2.5.3, last paragraph: where the prior standing orders come from. */
  test("sends the standing orders it was given to either planner", async () => {
    const { policy, boundary } = await startWithPolicy();
    for (const seamCall of Object.keys(SEAM_CALLS)) {
      await resolveWith(policy, seamCall);
    }
    const sentOrders = plannerCalls(boundary).map(
      ({ callArguments }) => JSON.parse(callArguments[0]).prior_standing_orders
    );
    assert.deepEqual(sentOrders, [STANDING_ORDERS, STANDING_ORDERS]);
  });

  /** A staff without standing orders sends none. */
  test("sends no standing orders when the strategic bank has none", async () => {
    const { policy, boundary } = await startWithPolicy();
    await policy.resolveStrategicFallback({
      ...SEAM_SCOPE,
      strategicBank: { active_standing_directives: null }
    });
    const [call] = plannerCalls(boundary);
    assert.equal(JSON.parse(call.callArguments[0]).prior_standing_orders ?? null, null);
  });
});

/** Design §2.5.3: results of a planner that are no full plan. */
describe("the ready policy when a planner gives no full plan", () => {
  /** The actions are still worth having. */
  test("joins the trivial directives with the bridge's actions without standing orders", async () => {
    const { policy, boundary } = await startWithPolicy();
    answerPlanner(boundary, "plan_strategic_fallback", {
      text: JSON.stringify(STRATEGIC_PLAN_WITHOUT_ORDERS)
    });
    const resolution = await resolveWith(policy, "resolveStrategicFallback");
    const trivial = await TRIVIAL_POLICY.resolveStrategicFallback();
    assert.deepEqual(resolution.value, {
      additionalStage2Actions: STRATEGIC_PLAN_WITHOUT_ORDERS.actions,
      standingDirectives: trivial.value.standingDirectives
    });
  });

  /** The executor holds that theater, and no prior plan is repeated. */
  test("holds a theater without a plan", async () => {
    const { policy, boundary } = await startWithPolicy();
    answerPlanner(boundary, "plan_theater_fallback", { text: JSON.stringify(NO_THEATER_PLAN) });
    assert.deepEqual(await resolveWith(policy, "resolveTheaterFallbackPlan"), HOLD_THEATER);
  });

  /** The orchestrator learns of the victory from its next request. */
  test("holds a theater when the bridge reports the end of the match, whatever the plan", async () => {
    const { policy, boundary } = await startWithPolicy();
    const wonPlan = {
      ...NO_THEATER_PLAN,
      plan: { operational: null, air: null, naval: null },
      match_ended: true
    };
    answerPlanner(boundary, "plan_theater_fallback", { text: JSON.stringify(wonPlan) });
    assert.deepEqual(await resolveWith(policy, "resolveTheaterFallbackPlan"), HOLD_THEATER);
  });
});

/** Builds the error of a planner whose session was damaged, or of a plain refusal. */
function plannerRefusal(consequences) {
  return JSON.stringify({
    code: "ENGINE_ERROR",
    message: "The engine failed.",
    scenario_error: null,
    fow_error_code: null,
    match_protocol_error_code: null,
    standard_ai_error_code: null,
    turn_discarded: false,
    match_closed: false,
    module_abi_version: null,
    types_abi_version: null,
    ...consequences
  });
}

/** Ways in which the policy gets no plan and leaves the turn to the trivial policy. */
const REASONS_FOR_THE_TRIVIAL_POLICY = [
  {
    reason: "the planner refuses the request",
    prepare({ boundary }, planner) {
      answerPlanner(boundary, planner, { error_json: plannerRefusal({}) });
    },
    plannersAsked: 1
  },
  {
    reason: "the planner traps",
    prepare: ({ boundary }, planner) => trapOnce(boundary, planner),
    plannersAsked: 1
  },
  {
    reason: "the instance is dead",
    prepare({ boundary, instance }) {
      trapOnce(boundary, "get_match_status");
      assert.throws(() => instance.getMatchStatus(), InstanceDeadError);
    },
    plannersAsked: 0
  },
  {
    reason: "the instance was replaced",
    prepare: ({ runtime }) => runtime.initWasm({ forceFreshInstance: true }),
    plannersAsked: 0
  },
  {
    reason: "the module has given out no handle",
    givesHandle: false,
    prepare() {},
    plannersAsked: 0
  }
];

/** Design §2.5.3: the policy never throws. */
describe("the ready policy when it cannot plan", () => {
  for (const { reason, prepare, plannersAsked, givesHandle } of REASONS_FOR_THE_TRIVIAL_POLICY) {
    for (const [seamCall, { input, planner }] of Object.entries(SEAM_CALLS)) {
      /** The orchestrator notices a dead instance itself, at its next request. */
      test(`${seamCall} returns the trivial policy's result when ${reason}`, async () => {
        const match = await startWithPolicy({ givesHandle });
        await prepare(match, planner);
        assert.deepEqual(
          await resolveWith(match.policy, seamCall),
          await TRIVIAL_POLICY[seamCall](input)
        );
        assert.equal(plannerCalls(match.boundary).length, plannersAsked);
      });
    }
  }

  for (const [seamCall, { planner }] of Object.entries(SEAM_CALLS)) {
    for (const consequence of ["turn_discarded", "match_closed"]) {
      /** Plans for a turn that is gone must not reach the orchestrator. */
      test(`${seamCall} fails for good when the planner reports ${consequence}`, async () => {
        const { policy, boundary } = await startWithPolicy();
        answerPlanner(boundary, planner, {
          error_json: plannerRefusal({ [consequence]: true })
        });
        const resolution = await resolveWith(policy, seamCall);
        assert.equal(resolution.ok, false);
        assert.equal(resolution.error.retryable, false);
      });
    }
  }

  /** A new transport of the orchestrator takes a new handle from the same module. */
  test("plans again on the instance of the newest handle", async () => {
    const { runtime, boundary, transportModule, policy, instance } = await startWithPolicy();
    const save = instance.saveMatch();
    const fresh = await runtime.initWasm({ forceFreshInstance: true });
    await transportModule.initWasm();
    fresh.loadScenario(MINI_ARCHIVE);
    fresh.loadMatch(save, LOAD_REQUEST);
    const resolution = await resolveWith(policy, "resolveTheaterFallbackPlan");
    assert.equal(resolution.value.kind, "generated_plan");
    assert.equal(plannerCalls(boundary).length, 1);
  });
});
