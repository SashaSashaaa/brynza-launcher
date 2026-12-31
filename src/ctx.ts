import { createContext, useContext } from "react";
import type { Queue } from "./queue";
import type { Account, Instance, Outcome, Progress, Settings, Startup, VersionList } from "./api";

export type Phase = "idle" | "working" | "running";
export type Page = "play" | "accounts" | "instances" | "mods" | "skins" | "worlds" | "journal" | "settings";
export type Ctx = {
  info: Startup;
  settings: Settings;
  change: (p: Partial<Settings>) => void;
  accounts: Account[];
  account: Account | null;
  setAccounts: (f: (all: Account[]) => Account[]) => void;
  list: VersionList | null;
  listError: string | null;
  retry: () => void;
  instances: Instance[];
  inst: Instance | null;
  reload: () => Promise<void>;
  phase: Phase;
  progress: Progress | null;
  /** Довга робота зі смугою прогресу; true — завершено успішно. */
  work: <T extends Outcome | object | null>(job: () => Promise<T>, done?: string) => Promise<T | null>;
  /** Коротка дія: показує помилку, якщо не вдалася. */
  act: (job: () => Promise<unknown>, done?: string | (() => string)) => Promise<boolean>;
  queue: Queue;
  go: (p: Page) => void;
};

export const AppCtx = createContext<Ctx | null>(null);
export const useApp = () => useContext(AppCtx)!;
