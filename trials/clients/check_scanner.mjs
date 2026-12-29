import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { setTimeout as wait } from "node:timers/promises";

// Run inside an isolated network with a fresh server for each transfer.
const [stage, sample] = process.argv.slice(2);
assert(["ready", "pending", "final"].includes(stage));
assert(process.env.TRIAL_ADMIN);
const api = "http://archive:8000/api/";
const accept = "application/json; version=10";

async function signIn() {
  for (let attempt = 0; attempt < 110; attempt++) {
    const response = await fetch(api + "token/", {
      method: "POST",
      headers: { Accept: accept, "Content-Type": "application/json" },
      body: JSON.stringify({ username: "admin", password: process.env.TRIAL_ADMIN }),
      signal: AbortSignal.timeout(10000),
      redirect: "error",
    }).catch(() => undefined);
    if (response?.ok) return (await response.json()).token;
    if (response && response.status < 500) throw new Error("Test sign-in failed");
    await wait(1000);
  }
  throw new Error("Test server did not start");
}

const token = await signIn();
assert(token);

async function get(name) {
  const response = await fetch(api + name, {
    headers: { Accept: accept, Authorization: "Token " + token },
    redirect: "error",
    signal: AbortSignal.timeout(10000),
  });
  assert.equal(response.status, 200);
  return response;
}

async function checkFolder() {
  for (let second = 0; second < 120; second++) {
    const documents = await (await get("documents/")).json();
    const tasks = await (await get("tasks/")).json();
    const imports = tasks.results.filter((task) => task.task_type === "consume_file");
    if (stage !== "final") {
      assert.equal(documents.count, 0);
      assert.equal(imports.length, 0);
      return;
    }
    assert(documents.count <= 1 && imports.length <= 1, "Duplicate import");
    assert.notEqual(imports[0]?.status, "failure");
    if (documents.count && imports[0]?.status === "success") {
      const [document] = documents.results;
      assert.equal(document.original_file_name, "scan.pdf");
      assert(document.content.trim().length > 0);
      const original = await get(`documents/${document.id}/download/?original=true`);
      const bytes = Buffer.from(await original.arrayBuffer());
      assert(bytes.equals(await readFile(sample)), "The downloaded original differs");
      console.log("Original bytes", bytes.length, "Text length", document.content.length);
      return;
    }
    await wait(1000);
  }
  throw new Error("The scan did not arrive");
}

await checkFolder();
console.log(stage, "passed");
