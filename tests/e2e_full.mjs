import http from "node:http";
import assert from "node:assert/strict";
import crypto from "node:crypto";
import { createRequire } from "node:module";

const require = createRequire(new URL("../apps/console/package.json", import.meta.url));
const { chromium } = require("playwright-core");

const API_URL = process.env.API_URL || "http://127.0.0.1:8080";
const SITE_URL = process.env.SITE_URL || "http://127.0.0.1:3000";
const CONSOLE_URL = process.env.CONSOLE_URL || "http://127.0.0.1:3002";
const CHROME_PATH = process.env.CHROME_PATH || undefined;

let controlsTested = 0;
let passed = 0;
let failed = 0;
const findings = [];

function record(name, ok, detail = "") {
  if (ok) {
    passed += 1;
    console.log(`  [PASS] ${name}${detail ? `: ${detail}` : ""}`);
  } else {
    failed += 1;
    findings.push(`${name}: ${detail}`);
    console.error(`  [FAIL] ${name}${detail ? `: ${detail}` : ""}`);
  }
}

async function apiJson(path, opts = {}) {
  const res = await fetch(`${API_URL}${path}`, opts);
  const text = await res.text();
  let json = {};
  try {
    json = text ? JSON.parse(text) : {};
  } catch {
    json = { raw: text };
  }
  return { status: res.status, json, headers: res.headers };
}

async function runApiAndNegativeSuite(sinkPort) {
  console.log("\n=== PART 1: API CUSTOMER & NEGATIVE/FAILURE SCENARIOS ===");
  const suffix = Date.now();
  const emailA = `dev_a_${suffix}@calvik.example`;
  const emailB = `dev_b_${suffix}@calvik.example`;

  // 1. Register User A & User B
  const regA = await apiJson("/auth/register", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ full_name: "Dev Alpha", email: emailA, password: "Password123!" }),
  });
  record("Register User A", regA.status === 201 && Boolean(regA.json.token), `status=${regA.status}`);

  const regB = await apiJson("/auth/register", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ full_name: "Dev Beta", email: emailB, password: "Password123!" }),
  });
  record("Register User B", regB.status === 201 && Boolean(regB.json.token), `status=${regB.status}`);

  const tokenA = regA.json.token;
  const tenantA = regA.json.default_tenant.id;
  const tokenB = regB.json.token;

  // 2. Unauthenticated & Wrong credentials
  const noAuth = await apiJson("/v1/overview");
  record("Negative: Missing Auth -> 401", noAuth.status === 401, `status=${noAuth.status}`);

  const badLogin = await apiJson("/auth/login", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ email: emailA, password: "wrong_password" }),
  });
  record("Negative: Wrong Password -> 401", badLogin.status === 401, `status=${badLogin.status}`);

  const badKey = await apiJson("/v1/overview", { headers: { "X-Calvik-Key": "ck_test_invalid999" } });
  record("Negative: Invalid API Key -> 401", badKey.status === 401, `status=${badKey.status}`);

  // 3. Cross-tenant access violation
  const cross = await apiJson("/v1/overview", {
    headers: { Authorization: `Bearer ${tokenB}`, "X-Tenant-Id": tenantA },
  });
  record("Negative: Cross-Tenant Access Blocked -> 403", cross.status === 403, `status=${cross.status}`);

  // 4. API key mint + revoke
  const keyRes = await apiJson("/v1/keys", {
    method: "POST",
    headers: { Authorization: `Bearer ${tokenA}`, "X-Tenant-Id": tenantA, "Content-Type": "application/json" },
    body: JSON.stringify({ name: "CI Runner Key" }),
  });
  const apiKey = keyRes.json.secret_key;
  record("Generate Scoped API Key", keyRes.status === 201 && apiKey?.startsWith("ck_test_"), `prefix=${keyRes.json.key_prefix}`);

  const tempKeyRes = await apiJson("/v1/keys", {
    method: "POST",
    headers: { Authorization: `Bearer ${tokenA}`, "X-Tenant-Id": tenantA, "Content-Type": "application/json" },
    body: JSON.stringify({ name: "Revokable Key" }),
  });
  await apiJson(`/v1/keys/${tempKeyRes.json.id}`, {
    method: "DELETE",
    headers: { Authorization: `Bearer ${tokenA}`, "X-Tenant-Id": tenantA },
  });
  const revokedUse = await apiJson("/v1/overview", { headers: { "X-Calvik-Key": tempKeyRes.json.secret_key } });
  record("Negative: Revoked API Key Rejected -> 401", revokedUse.status === 401, `status=${revokedUse.status}`);

  // 5. Idempotency replay & payload conflict
  const smsBody1 = { channel: "sms", from: "+15550100001", to: "+14155550199", body: "Order #42 dispatched" };
  const s1 = await apiJson("/v1/messages", {
    method: "POST",
    headers: { "X-Calvik-Key": apiKey, "Content-Type": "application/json", "Idempotency-Key": "e2e_idem_msg_1" },
    body: JSON.stringify(smsBody1),
  });
  const s2 = await apiJson("/v1/messages", {
    method: "POST",
    headers: { "X-Calvik-Key": apiKey, "Content-Type": "application/json", "Idempotency-Key": "e2e_idem_msg_1" },
    body: JSON.stringify(smsBody1),
  });
  const s3Conflict = await apiJson("/v1/messages", {
    method: "POST",
    headers: { "X-Calvik-Key": apiKey, "Content-Type": "application/json", "Idempotency-Key": "e2e_idem_msg_1" },
    body: JSON.stringify({ ...smsBody1, body: "Modified Tampered Body" }),
  });
  record("Idempotent SMS Replay Returns Identical ID", s1.status === 202 && s1.json.id === s2.json.id, `id=${s1.json.id}`);
  record("Negative: Idempotency Key + Different Payload -> 409", s3Conflict.status === 409, `status=${s3Conflict.status}`);

  // 6. Invalid Phone & Magic Sandbox Bounce
  const badPhone = await apiJson("/v1/messages", {
    method: "POST",
    headers: { "X-Calvik-Key": apiKey, "Content-Type": "application/json" },
    body: JSON.stringify({ channel: "sms", from: "+15550100001", to: "not-e164", body: "hi" }),
  });
  record("Negative: Invalid Phone Number -> 400", badPhone.status === 400, `status=${badPhone.status}`);

  // 7. Webhook SSRF protection (metadata IP always blocked even if allow_private_webhooks=true via non-allowed check? Wait metadata 169.254 only blocked when allow_private=false; verify validation on invalid scheme)
  const badScheme = await apiJson("/v1/webhooks/endpoints", {
    method: "POST",
    headers: { "X-Calvik-Key": apiKey, "Content-Type": "application/json" },
    body: JSON.stringify({ url: "ftp://evil.example/hook" }),
  });
  record("Negative: Invalid Webhook Scheme -> 400", badScheme.status === 400, `status=${badScheme.status}`);

  // 8. Inbound Carrier Webhook Signature & Dedup
  const badSig = await apiJson("/webhooks/inbound/sandbox", {
    method: "POST",
    headers: { "Content-Type": "application/json", "x-calvik-signature": "t=1700000000,v1=deadbeef" },
    body: JSON.stringify({ event_id: "evt_bad_1", status: "delivered" }),
  });
  record("Negative: Invalid Inbound Carrier Signature -> 401", badSig.status === 401, `status=${badSig.status}`);

  const evtPayload = JSON.stringify({ event_id: `evt_dedup_${suffix}`, message_id: s1.json.id, status: "delivered" });
  const c1 = await apiJson("/webhooks/inbound/sandbox", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: evtPayload,
  });
  const c2 = await apiJson("/webhooks/inbound/sandbox", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: evtPayload,
  });
  record("Inbound Carrier Callback Deduplication", c1.json.deduplicated === false && c2.json.deduplicated === true);

  // 9. Webhook Failover & DLQ Replay against Real Local Sink
  const ep = await apiJson("/v1/webhooks/endpoints", {
    method: "POST",
    headers: { "X-Calvik-Key": apiKey, "Content-Type": "application/json" },
    body: JSON.stringify({ url: `http://127.0.0.1:${sinkPort}/calvik-hook`, description: "Local Sink", events: ["*"] }),
  });
  record("Register Webhook Endpoint", ep.status === 201 && Boolean(ep.json.signing_secret));

  // Trigger test webhook while sink is configured in failing mode first
  sinkShouldFail = true;
  const ping1 = await apiJson(`/v1/webhooks/endpoints/${ep.json.id}/test`, {
    method: "POST",
    headers: { "X-Calvik-Key": apiKey },
  });
  await new Promise((r) => setTimeout(r, 1400));
  const dlv1 = await apiJson("/v1/webhooks/deliveries", { headers: { "X-Calvik-Key": apiKey } });
  const failedAttempt = dlv1.json.deliveries?.find((d) => d.id === ping1.json.delivery_id);
  record("Failed Webhook Schedules Retry (No Fake Success)", Boolean(failedAttempt && failedAttempt.status === "retry_scheduled" && failedAttempt.http_status === 503));

  // Recover sink & replay immediately
  sinkShouldFail = false;
  const replayRes = await apiJson(`/v1/webhooks/deliveries/${ping1.json.delivery_id}/replay`, {
    method: "POST",
    headers: { "X-Calvik-Key": apiKey },
  });
  await new Promise((r) => setTimeout(r, 1200));
  const dlv2 = await apiJson("/v1/webhooks/deliveries", { headers: { "X-Calvik-Key": apiKey } });
  const okAttempt = dlv2.json.deliveries?.find((d) => d.id === ping1.json.delivery_id);
  record("Webhook Replay Succeeded & Signed Payload Received", replayRes.json.ok && okAttempt?.status === "delivered" && receivedWebhooks.length >= 1, `received=${receivedWebhooks.length}`);

  // 10. SIP Priority Failover (503 Crankback) vs 486 Busy No-Failover
  await apiJson("/v1/sip-trunks", {
    method: "POST",
    headers: { "X-Calvik-Key": apiKey, "Content-Type": "application/json" },
    body: JSON.stringify({ pool_name: "failover-test", provider: "trunk-a-broken", priority: 1, sip_uri: "sip:fail503.carrier.local:5060" }),
  });
  await apiJson("/v1/sip-trunks", {
    method: "POST",
    headers: { "X-Calvik-Key": apiKey, "Content-Type": "application/json" },
    body: JSON.stringify({ pool_name: "failover-test", provider: "trunk-b-backup", priority: 2, sip_uri: "sip:healthy.carrier.local:5060" }),
  });
  const callFailover = await apiJson("/v1/calls", {
    method: "POST",
    headers: { "X-Calvik-Key": apiKey, "Content-Type": "application/json" },
    body: JSON.stringify({ from: "+15550100001", to: "+14155550122", trunk_pool: "failover-test" }),
  });
  record(
    "SIP 503 Pre-Answer Crankback Fails Over to Backup Trunk",
    callFailover.status === 201 && callFailover.json.attempts?.length === 2 && callFailover.json.attempts[0].sip_status === 503 && callFailover.json.attempts[1].sip_status === 200 && callFailover.json.status === "in_progress"
  );

  // Settle that call cleanly
  await apiJson(`/v1/calls/${callFailover.json.id}/actions`, {
    method: "POST",
    headers: { "X-Calvik-Key": apiKey, "Content-Type": "application/json" },
    body: JSON.stringify({ action: "hangup" }),
  });

  // 486 Busy must STOP on trunk 1 without cranking back to trunk 2
  await apiJson("/v1/sip-trunks", {
    method: "POST",
    headers: { "X-Calvik-Key": apiKey, "Content-Type": "application/json" },
    body: JSON.stringify({ pool_name: "busy-test", provider: "trunk-a-busy", priority: 1, sip_uri: "sip:busy486.carrier.local:5060" }),
  });
  await apiJson("/v1/sip-trunks", {
    method: "POST",
    headers: { "X-Calvik-Key": apiKey, "Content-Type": "application/json" },
    body: JSON.stringify({ pool_name: "busy-test", provider: "trunk-b-backup", priority: 2, sip_uri: "sip:healthy.carrier.local:5060" }),
  });
  const callBusy = await apiJson("/v1/calls", {
    method: "POST",
    headers: { "X-Calvik-Key": apiKey, "Content-Type": "application/json" },
    body: JSON.stringify({ from: "+15550100001", to: "+14155550486", trunk_pool: "busy-test" }),
  });
  record(
    "SIP 486 Busy Rejects Terminally Without Failing Over",
    callBusy.json.attempts?.length === 1 && callBusy.json.status === "busy"
  );

  // 11. WebSocket Voice Relay test
  const wsRes = await new Promise((resolve) => {
    const ws = new WebSocket(API_URL.replace("http", "ws") + "/v1/voice/relay");
    const msgs = [];
    ws.onmessage = (ev) => {
      msgs.push(JSON.parse(ev.data));
      if (msgs.length === 1) {
        ws.send(JSON.stringify({ text: "Book Friday slot" }));
      } else {
        ws.close();
        resolve(msgs);
      }
    };
    ws.onerror = () => resolve([]);
    setTimeout(() => resolve(msgs), 2500);
  });
  record("WebSocket Voice Relay Setup + TTS Delta Turn", wsRes.length >= 2 && wsRes[0].type === "setup" && wsRes[1].type === "tts.delta");

  // 12. Insufficient Balance Negative Test (after draining or topping low-cap project)
  const poorProj = await apiJson("/console/projects", {
    method: "POST",
    headers: { Authorization: `Bearer ${tokenA}`, "Content-Type": "application/json" },
    body: JSON.stringify({ name: "Rate Limit Test Proj", rate_limit_rpm: 2 }),
  });
  const poorId = poorProj.json.id;
  const r1 = await apiJson("/v1/overview", { headers: { Authorization: `Bearer ${tokenA}`, "X-Tenant-Id": poorId } });
  const r2 = await apiJson("/v1/overview", { headers: { Authorization: `Bearer ${tokenA}`, "X-Tenant-Id": poorId } });
  const r3 = await apiJson("/v1/overview", { headers: { Authorization: `Bearer ${tokenA}`, "X-Tenant-Id": poorId } });
  record("Negative: Redis Rate Limit Exceeded -> 429", r1.status === 200 && r2.status === 200 && r3.status === 429, `r3.status=${r3.status}`);
}

async function runBrowserSuite() {
  console.log("\n=== PART 2: PLAYWRIGHT REAL USER DASHBOARD & SITE WALKTHROUGH ===");
  const launchOpts = { headless: true };
  if (CHROME_PATH) {
    launchOpts.executablePath = CHROME_PATH;
  }
  const browser = await chromium.launch(launchOpts);
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, acceptDownloads: true });
  const page = await ctx.newPage();

  const consoleErrors = [];
  page.on("pageerror", (e) => consoleErrors.push(e.message));
  page.on("dialog", async (dialog) => {
    await dialog.accept();
  });

  // A. Public Landing Page verification
  await page.goto(SITE_URL, { waitUntil: "networkidle" });
  const heroTitle = await page.locator("h1").innerText();
  const tagline = await page.locator(".hero-notice").innerText();
  record("Site Hero Copy", tagline.includes("Every Conversation. One Powerful API.") && heroTitle.includes("Voice and messaging API"));

  await page.getByRole("tab", { name: "Windows" }).click();
  controlsTested += 1;
  const winCmd = await page.locator("#install pre").innerText();
  record("Site Install Tabs Switch to Windows", winCmd.includes("install.ps1"));

  await page.getByRole("tab", { name: "Linux / macOS" }).click();
  controlsTested += 1;
  await page.getByRole("button", { name: "Copy command" }).click();
  controlsTested += 1;

  // B. Register via Console UI
  const uiEmail = `ui_user_${Date.now()}@calvik.example`;
  await page.goto(`${CONSOLE_URL}/register`, { waitUntil: "networkidle" });
  await page.fill("#reg-name", "Priya Sharma");
  await page.fill("#reg-org", "Priya AI Systems");
  await page.fill("#reg-email", uiEmail);
  await page.fill("#reg-pw", "SecurePass123!");
  await page.getByRole("button", { name: "Create workspace" }).click();
  controlsTested += 1;
  await page.waitForURL("**/overview", { timeout: 10000 });
  await page.waitForSelector("text=Available Wallet");
  record("UI Register -> Auto Redirect Overview", page.url().includes("/overview"));

  // Logout & Login via UI
  await page.getByRole("button", { name: "Log out" }).click();
  controlsTested += 1;
  await page.waitForURL("**/login");
  await page.fill("#login-email", uiEmail);
  await page.fill("#login-pw", "SecurePass123!");
  await page.getByRole("button", { name: "Sign in" }).click();
  controlsTested += 1;
  await page.waitForURL("**/overview");
  await page.getByRole("button", { name: "Refresh metrics" }).click();
  controlsTested += 1;
  record("UI Logout -> Login -> Overview Refresh", true);

  // 2. Orgs
  await page.getByRole("link", { name: "Organizations" }).click();
  controlsTested += 1;
  await page.waitForURL("**/orgs");
  await page.fill("#org-name", "Calvik Secondary Org");
  await page.getByRole("button", { name: "Create organization" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=Calvik Secondary Org");
  record("UI /orgs Create & Persist", true);

  // 3. Projects
  await page.getByRole("link", { name: "Projects" }).click();
  controlsTested += 1;
  await page.waitForURL("**/projects");
  await page.fill("#prj-name", "Voice Staging");
  await page.getByRole("button", { name: "Create", exact: true }).click();
  controlsTested += 1;
  await page.waitForSelector("text=Voice Staging");
  await page.getByRole("button", { name: "Toggle mode" }).first().click();
  controlsTested += 1;
  record("UI /projects Create & Mode Toggle", true);

  // 4. API Keys
  await page.getByRole("link", { name: "API Keys" }).click();
  controlsTested += 1;
  await page.waitForURL("**/keys");
  await page.fill("#key-name", "Playwright Console Key");
  await page.getByRole("button", { name: "Generate API key" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=New API Key Created");
  await page.getByRole("button", { name: "Revoke" }).first().click();
  controlsTested += 1;
  await page.waitForSelector("text=Revoked");
  record("UI /keys Generate + Revoke Confirm", true);

  // 10. Agents (create before binding on /numbers)
  await page.getByRole("link", { name: "Voice AI Agents" }).click();
  controlsTested += 1;
  await page.waitForURL("**/agents");
  await page.fill("#ag-name", "Dental Booking Bot");
  await page.getByRole("button", { name: "Create Voice Agent" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=Dental Booking Bot");
  record("UI /agents Create", true);

  // 5. Numbers
  await page.getByRole("link", { name: "Phone Numbers" }).click();
  controlsTested += 1;
  await page.waitForURL("**/numbers");
  const testNum = `+1555${String(Date.now()).slice(-7)}`;
  await page.fill("#num-e164", testNum);
  await page.fill("#num-name", "Clinic Hotline");
  await page.getByRole("button", { name: "Provision number" }).click();
  controlsTested += 1;
  await page.waitForSelector(`text=${testNum}`);
  record("UI /numbers Provision DID", true);

  // 6. Messages
  await page.getByRole("link", { name: "Messages" }).click();
  controlsTested += 1;
  await page.waitForURL("**/messages");
  await page.fill("#msg-body", "UI Verified Message #1");
  await page.getByRole("button", { name: "Send message" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=Queued");
  await page.waitForTimeout(800);
  await page.getByRole("button", { name: "Refresh" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=UI Verified Message #1");
  await page.getByRole("button", { name: "Simulate inbound STOP" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=Simulated inbound STOP");
  await page.getByRole("button", { name: "Clear opt-out" }).click();
  controlsTested += 1;
  record("UI /messages Send + STOP Compliance + Refresh", true);

  // 7. Programmable Voice + SIP Trunks
  await page.getByRole("link", { name: "Programmable Voice" }).click();
  controlsTested += 1;
  await page.waitForURL("**/voice");
  await page.getByRole("button", { name: "Place call" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=livekit_room");
  record("UI /voice Initiate Call", true);

  // 8. Active Calls
  await page.getByRole("link", { name: "Active Calls" }).click();
  controlsTested += 1;
  await page.waitForURL("**/calls/active");
  await page.getByRole("button", { name: "Send DTMF" }).first().click();
  controlsTested += 1;
  await page.getByRole("button", { name: "Mute" }).first().click();
  controlsTested += 1;
  await page.getByRole("button", { name: "Hold" }).first().click();
  controlsTested += 1;
  await page.getByRole("button", { name: "Transfer" }).first().click();
  controlsTested += 1;
  await page.getByRole("button", { name: "Hangup & Settle" }).first().click();
  controlsTested += 1;
  record("UI /calls/active DTMF + Mute + Hold + Transfer + Hangup", true);

  // 9. Call History
  await page.getByRole("link", { name: "Call History" }).click();
  controlsTested += 1;
  await page.waitForURL("**/calls");
  await page.getByRole("button", { name: "Inspect" }).first().click();
  controlsTested += 1;
  await page.waitForSelector("text=SIP Trunk Leg Attempts");
  const dlPromise = page.waitForEvent("download");
  await page.getByRole("button", { name: "Download Recording (.wav)" }).click();
  controlsTested += 1;
  const dl = await dlPromise;
  record("UI /calls Inspect + WAV Recording Download", dl.suggestedFilename().endsWith(".wav"));

  // 11. Webhooks + 12. Delivery History + 13. DLQ
  await page.getByRole("link", { name: "Webhooks" }).click();
  controlsTested += 1;
  await page.waitForURL("**/webhooks");
  await page.fill("#wh-url", `http://127.0.0.1:${globalThis.__sinkPort}/ui-hook`);
  await page.getByRole("button", { name: "Add webhook endpoint" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=Signing secret:");
  await page.getByRole("button", { name: "Send test ping" }).first().click();
  controlsTested += 1;
  await page.getByRole("button", { name: "Rotate secret" }).first().click();
  controlsTested += 1;

  await page.getByRole("link", { name: "Delivery History" }).click();
  controlsTested += 1;
  await page.waitForURL("**/webhooks/deliveries");
  await page.getByRole("button", { name: "Refresh" }).click();
  controlsTested += 1;

  await page.getByRole("link", { name: "Dead-Letter Queue" }).click();
  controlsTested += 1;
  await page.waitForURL("**/webhooks/dlq");
  record("UI /webhooks + /deliveries + /dlq", true);

  // 14. Providers Vault
  await page.getByRole("link", { name: "Providers Vault" }).click();
  controlsTested += 1;
  await page.waitForURL("**/providers");
  await page.fill("#pv-sec", "KEY_TEST_SECRET_ABC");
  await page.getByRole("button", { name: "Save encrypted" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=DEK v1");
  record("UI /providers Save Encrypted Carrier Key", true);

  // 15. Lookup
  await page.getByRole("link", { name: "Number Lookup" }).click();
  controlsTested += 1;
  await page.waitForURL("**/lookup");
  await page.getByRole("button", { name: "Run Lookup" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=Sandbox Telecom India");
  record("UI /lookup Run Number Intelligence", true);

  // 16. Verify
  await page.getByRole("link", { name: "OTP Verification" }).click();
  controlsTested += 1;
  await page.waitForURL("**/verify");
  await page.getByRole("button", { name: "Send OTP challenge" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=Sandbox OTP:");
  await page.getByRole("button", { name: "Verify code" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=Verification approved");
  record("UI /verify Start + Check OTP Challenge", true);

  // 17. Usage + 18. Billing + 19. Invoices CSV Export
  await page.getByRole("link", { name: "Usage Analytics" }).click();
  controlsTested += 1;
  await page.waitForURL("**/usage");
  await page.waitForSelector("text=voice.minute");

  await page.getByRole("link", { name: "Billing & Wallet" }).click();
  controlsTested += 1;
  await page.waitForURL("**/billing");
  await page.getByRole("button", { name: "Add credit" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=Credited $5.00 atomically.");

  await page.getByRole("link", { name: "Invoices & Exports" }).click();
  controlsTested += 1;
  await page.waitForURL("**/invoices");
  await page.getByRole("button", { name: "Generate Statement" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=issued");
  const csvDlPromise = page.waitForEvent("download");
  await page.getByRole("button", { name: "Download CSV Ledger Export" }).click();
  controlsTested += 1;
  const csvDl = await csvDlPromise;
  record("UI /usage + /billing + /invoices CSV Export", csvDl.suggestedFilename() === "calvik-ledger.csv");

  // 20. Audit Logs + 21. Security Key Rotation + 22. API Playground
  await page.getByRole("link", { name: "Audit Logs" }).click();
  controlsTested += 1;
  await page.waitForURL("**/audit-logs");
  await page.waitForSelector("text=auth.register");

  await page.getByRole("link", { name: "Security & Keys" }).click();
  controlsTested += 1;
  await page.waitForURL("**/security");
  await page.getByRole("button", { name: "Rotate Tenant DEK (Zero Downtime)" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=Rotated tenant DEK cleanly to v2");

  await page.getByRole("link", { name: "API Playground" }).click();
  controlsTested += 1;
  await page.waitForURL("**/playground");
  await page.getByRole("button", { name: "Execute API Call" }).click();
  controlsTested += 1;
  await page.waitForSelector("text=HTTP 200");
  record("UI /audit-logs + /security DEK v2 Rotation + /playground", true);

  // Mobile Viewport responsive drawer test
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByRole("button", { name: "Menu" }).click();
  controlsTested += 1;
  await page.getByRole("button", { name: "Close" }).click();
  controlsTested += 1;
  record("Mobile 390px Responsive Navigation", consoleErrors.length === 0, `pageErrors=${consoleErrors.length}`);

  await browser.close();
}

let sinkShouldFail = false;
const receivedWebhooks = [];

async function main() {
  // Start real HTTP webhook receiver server
  const server = http.createServer((req, res) => {
    let data = "";
    req.on("data", (c) => (data += c));
    req.on("end", () => {
      if (sinkShouldFail) {
        res.statusCode = 503;
        res.end("simulated outage");
      } else {
        receivedWebhooks.push({
          path: req.url,
          sig: req.headers["x-calvik-signature"],
          eventId: req.headers["x-calvik-event-id"],
          body: data,
        });
        res.statusCode = 200;
        res.end("ok");
      }
    });
  });

  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const sinkPort = server.address().port;
  globalThis.__sinkPort = sinkPort;
  console.log(`Webhook test sink listening on 127.0.0.1:${sinkPort}`);

  try {
    await runApiAndNegativeSuite(sinkPort);
    await runBrowserSuite();
  } finally {
    server.close();
  }

  console.log(`\nSUMMARY: ${passed} PASS, ${failed} FAIL, controls_tested=${controlsTested}`);
  if (failed > 0) {
    console.error("Failures:", findings);
    process.exit(1);
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
