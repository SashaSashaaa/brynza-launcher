import { expect, it } from "vitest";
import type { Outcome } from "./api";
import { Queue, share } from "./queue";

const tick = () => new Promise((r) => setTimeout(r));
function setup() {
  const log: string[] = [];
  let end: (o: Outcome) => void = () => {};
  let fail: (e: string) => void = () => {};
  const q = new Queue(() => end("cancelled"));
  const add = (key: string) =>
    q.add({
      key,
      instance: "a",
      title: key,
      iconUrl: null,
      run: () => {
        log.push(key);
        return new Promise((ok, no) => ((end = ok), (fail = no)));
      },
    });
  const states = () =>
    q
      .get()
      .jobs.map((j) => `${j.key}:${j.state}`)
      .join(" ");
  return { q, log, add, states, end: () => end("done"), fail: () => fail("немає мережі") };
}

it("ставить по одному й не дублює", async () => {
  const t = setup();
  ["a", "b", "a", "c"].forEach(t.add);
  expect(t.states()).toBe("a:run b:wait c:wait");
  t.end();
  await tick();
  expect(t.states()).toBe("a:done b:run c:wait");
  expect(t.log).toEqual(["a", "b"]);
});

it("помилка не зупиняє чергу, і мод можна повторити", async () => {
  const t = setup();
  ["a", "b"].forEach(t.add);
  t.fail();
  await tick();
  t.end();
  await tick();
  expect(t.states()).toBe("a:fail b:done");
  t.add("a");
  expect(t.states()).toBe("a:run");
});

it("скасовує один або всі", async () => {
  const t = setup();
  ["a", "b", "c", "d"].forEach(t.add);
  t.q.cancel("c");
  t.q.cancel("a");
  await tick();
  expect(t.states()).toBe("b:run d:wait");
  t.q.cancelAll();
  await tick();
  expect(t.states()).toBe("");
  t.add("a");
  expect(t.states()).toBe("a:run");
});

it("рахує частку всієї черги", async () => {
  const t = setup();
  ["a", "b"].forEach(t.add);
  t.q.setProgress({ stage: "", doneFiles: 0, totalFiles: 1, doneBytes: 50, totalBytes: 100 });
  expect(share(t.q.get().jobs, t.q.get().progress)).toBe(25);
  t.end();
  await tick();
  expect(share(t.q.get().jobs, t.q.get().progress)).toBe(50);
  t.end();
  await tick();
  expect(share(t.q.get().jobs, null)).toBeNull();
});
