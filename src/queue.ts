import { useSyncExternalStore } from "react";
import type { Outcome, Progress } from "./api";
import { errorText, percent } from "./lib";

export type Job = {
  /** Профіль і проєкт: те саме двічі в чергу не потрапляє. */
  key: string;
  instance: string;
  title: string;
  iconUrl: string | null;
  run: () => Promise<Outcome>;
  state: "wait" | "run" | "done" | "fail";
  error?: string;
};
type State = { jobs: Job[]; progress: Progress | null };

/** Встановлює по одному; помилка в одному моді не зупиняє решту. */
export class Queue {
  private state: State = { jobs: [], progress: null };
  private listeners = new Set<() => void>();
  private busy = false;
  constructor(private stop: () => void) {}

  get = () => this.state;
  subscribe = (f: () => void) => {
    this.listeners.add(f);
    return () => void this.listeners.delete(f);
  };
  private set(next: Partial<State>) {
    this.state = { ...this.state, ...next };
    this.listeners.forEach((f) => f());
  }
  private patch(key: string, p: Partial<Job>) {
    this.set({ jobs: this.state.jobs.map((j) => (j.key === key ? { ...j, ...p } : j)) });
  }
  setProgress(progress: Progress) {
    if (this.busy) this.set({ progress });
  }

  add(job: Omit<Job, "state" | "error">) {
    const active = this.state.jobs.some((j) => j.state === "wait" || j.state === "run");
    if (this.state.jobs.some((j) => j.key === job.key && (j.state === "wait" || j.state === "run"))) return;
    const rest = this.state.jobs.filter((j) => j.key !== job.key && (active || j.state !== "done"));
    this.set({ jobs: [...rest, { ...job, state: "wait" }] });
    void this.pump();
  }
  cancel(key: string) {
    const job = this.state.jobs.find((j) => j.key === key);
    if (job?.state === "run") this.stop();
    else this.set({ jobs: this.state.jobs.filter((j) => j.key !== key) });
  }
  cancelAll() {
    this.set({ jobs: this.state.jobs.filter((j) => j.state === "run") });
    if (this.busy) this.stop();
  }
  clear() {
    this.set({ jobs: this.state.jobs.filter((j) => j.state === "wait" || j.state === "run") });
  }

  private async pump() {
    if (this.busy) return;
    this.busy = true;
    for (let job; (job = this.state.jobs.find((j) => j.state === "wait"));) {
      const { key, run } = job;
      this.set({ progress: null });
      this.patch(key, { state: "run" });
      try {
        if ((await run()) === "cancelled") this.set({ jobs: this.state.jobs.filter((j) => j.key !== key) });
        else this.patch(key, { state: "done" });
      } catch (e) {
        this.patch(key, { state: "fail", error: errorText(e) });
      }
    }
    this.busy = false;
    this.set({ progress: null });
  }
}

/** Скільки відсотків усієї черги готово; null — нічого не завантажується. */
export function share(jobs: Job[], progress: Progress | null): number | null {
  if (!jobs.some((j) => j.state === "wait" || j.state === "run")) return null;
  const done = jobs.filter((j) => j.state === "done" || j.state === "fail").length;
  return Math.floor(((done + ((progress && percent(progress)) ?? 0) / 100) / jobs.length) * 100);
}

export const useQueue = (q: Queue) => useSyncExternalStore(q.subscribe, q.get);
