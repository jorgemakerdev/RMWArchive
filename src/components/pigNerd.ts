// Talk and blink are mutually exclusive and share the same four-frame sprite sheet.

import pigUrl from "../assets/pig_nerd.png";

const FRAME = 32;
const SHEET_FRAMES = 4;

type Mode = "idle" | "talk";

export class PigNerd {
  readonly el: HTMLElement;
  private readonly step: number;
  private mode: Mode = "idle";
  private frame = 0;
  private scheduleTimer = 0;
  private seqTimer = 0;
  private talkTimer = 0;
  private destroyed = false;

  // Integer scaling preserves pixel boundaries.
  constructor(host: HTMLElement, scale = 2) {
    const s = Math.max(1, Math.round(scale));
    this.step = FRAME * s;
    this.el = document.createElement("div");
    this.el.className = "pig-nerd";
    this.el.style.setProperty("--pig-url", `url(${pigUrl})`);
    this.el.style.setProperty("--pig-size", `${FRAME * s}px`);
    this.el.style.setProperty("--pig-sheet", `${FRAME * SHEET_FRAMES * s}px ${FRAME * s}px`);
    host.appendChild(this.el);
    this.setFrame(0);
  }

  start(): this {
    this.setFrame(0);
    this.scheduleBlink();
    return this;
  }

  destroy() {
    this.destroyed = true;
    window.clearTimeout(this.scheduleTimer);
    window.clearTimeout(this.seqTimer);
    window.clearTimeout(this.talkTimer);
  }

  private alive(): boolean {
    // Animation timers stop when the host leaves the document.
    if (this.destroyed) return false;
    if (!this.el.isConnected) {
      this.destroy();
      return false;
    }
    return true;
  }

  private setFrame(n: number) {
    this.frame = n;
    this.el.style.backgroundPosition = `-${n * this.step}px 0`;
  }

  private scheduleBlink() {
    if (!this.alive() || this.mode === "talk") return;
    window.clearTimeout(this.scheduleTimer);
    const delay = 2400 + Math.random() * 3600;
    this.scheduleTimer = window.setTimeout(() => this.blink(), delay);
  }

  blinkNow() {
    if (this.mode !== "talk") this.blink();
  }

  private blink(double = Math.random() < 0.18) {
    if (!this.alive() || this.mode === "talk") return;
    window.clearTimeout(this.scheduleTimer);
    this.runSequence(
      [
        [1, 50],
        [2, 75],
        [1, 50],
        [0, 0],
      ],
      () => {
        if (this.mode === "talk") return;
        if (double) {
          this.seqTimer = window.setTimeout(() => this.blink(false), 130);
        } else {
          this.scheduleBlink();
        }
      }
    );
  }

  private runSequence(steps: [number, number][], done: () => void) {
    let i = 0;
    const tick = () => {
      if (!this.alive()) return;
      if (i >= steps.length) {
        done();
        return;
      }
      const [f, d] = steps[i++];
      this.setFrame(f);
      if (d > 0) this.seqTimer = window.setTimeout(tick, d);
      else done();
    };
    tick();
  }

  startTalk() {
    if (this.mode === "talk") return;
    this.mode = "talk";
    window.clearTimeout(this.scheduleTimer);
    window.clearTimeout(this.seqTimer);
    this.setFrame(0);
    this.talkTimer = window.setTimeout(() => this.talkLoop(), 100);
  }

  private talkLoop() {
    if (this.mode !== "talk" || !this.alive()) return;
    this.setFrame(this.frame === 0 ? 3 : 0);
    this.talkTimer = window.setTimeout(() => this.talkLoop(), 100);
  }

  stopTalk() {
    if (this.mode !== "talk") return;
    this.mode = "idle";
    window.clearTimeout(this.talkTimer);
    this.setFrame(0);
    this.scheduleBlink();
  }
}
