import type { SplashPhase } from "../splashTransition";

// Cold-session singleton guard: never re-trigger splash on route changes or re-renders.
let sessionSplashConsumed = false;

class SplashTransitionStore {
  phase = $state<SplashPhase>(sessionSplashConsumed ? "done" : "holding");
  handoffStarted = $state(sessionSplashConsumed);

  active = $derived(this.phase !== "done");

  markExiting(): void {
    if (sessionSplashConsumed || this.phase !== "holding") return;
    this.phase = "exiting";
  }

  markHandoff(): void {
    if (this.handoffStarted) return;
    this.handoffStarted = true;
  }

  finish(): void {
    sessionSplashConsumed = true;
    this.handoffStarted = true;
    this.phase = "done";
  }
}

export const splashTransitionStore = new SplashTransitionStore();
