import { copies } from "./copies.svelte";
import { editor } from "./editor.svelte";
import { length, mediaFor, toFrame, type Media, type Program, type Segment } from "./timeline";

/** Lands just inside a frame, so rounding cannot show the one before it. */
const NUDGE = 0.002;
/** Sound further than this many seconds from the picture jumps back into place. */
const DRIFT = 0.1;
/** Sound closer than that, but off by more than this, speeds up or slows down until they meet. */
const LAG = 0.02;
/** Starting to play takes about this many seconds, so the next clip starts this early. */
const HEAD_START = 0.05;
/** Files that take longer than this many milliseconds to move around in get a light copy. */
const SLOW_SEEK = 40;
/** A light copy of anything longer than this many seconds takes too long to make. */
const LONGEST_COPY = 20 * 60;

let context: AudioContext | undefined;

/** A media element that always moves to the newest time asked for, skipping any in between. */
class Deck {
  readonly element: HTMLMediaElement;
  media = $state.raw<Media | null>(null);
  /** What is loaded, or null when there is nothing yet that will play. */
  url = $state.raw<string | null>(null);
  /** Called when the frame that was asked for is showing. */
  onsettle = () => {};
  /** Typical milliseconds to reach a new time. */
  seekTime = 0;
  #pending: number | null = null;
  #seekBegan = 0;
  #amplifier: GainNode | undefined;

  constructor(kind: "video" | "audio") {
    this.element = document.createElement(kind);
    this.element.preload = "auto";
    this.element.crossOrigin = "anonymous";
    this.element.addEventListener("loadedmetadata", () => this.#check());
    this.element.addEventListener("loadeddata", () => this.settled && this.onsettle());
    this.element.addEventListener("seeked", () => {
      this.seekTime += (performance.now() - this.#seekBegan - this.seekTime) * 0.25;
      this.#seek();
    });
    this.element.addEventListener("error", () => this.#reject());
  }

  /** Whether the frame that was asked for is the one showing. */
  get settled() {
    const { seeking, readyState } = this.element;
    return this.#pending === null && !seeking && readyState >= HTMLMediaElement.HAVE_CURRENT_DATA;
  }

  set gain(gain: number) {
    // Elements only go up to full volume. Louder needs Web Audio.
    if (gain > 1 && !this.#amplifier) {
      context ??= new AudioContext();
      this.#amplifier = context.createGain();
      context.createMediaElementSource(this.element).connect(this.#amplifier);
      this.#amplifier.connect(context.destination);
    }
    this.element.volume = this.#amplifier ? 1 : gain;
    if (this.#amplifier) this.#amplifier.gain.value = gain;
  }

  /** Whether this deck already has what should be played for a file. */
  holds(media: Media) {
    return this.url !== null && this.url === copies.url(media);
  }

  cue(media: Media, time: number) {
    const url = copies.url(media);
    if (url !== this.url) {
      this.close();
      this.url = url;
      if (url) this.element.src = url;
    }
    this.media = media;
    this.#pending = time;
    this.#seek();
  }

  play() {
    void context?.resume();
    // Pausing before playback begins rejects the promise, which is fine.
    this.element.play().catch(() => {});
  }

  close() {
    this.media = null;
    this.url = null;
    this.seekTime = 0;
    this.element.removeAttribute("src");
    this.element.load();
  }

  /** Some files load without an error but have no picture, or no end to seek to. */
  #check() {
    const { element } = this;
    const blank = element instanceof HTMLVideoElement && this.media?.video && !element.videoWidth;
    if (blank || !Number.isFinite(element.duration)) this.#reject();
    else this.#seek();
  }

  /** Gives up on a file that does not play here, until there is a copy that does. */
  #reject() {
    if (!this.media) return;
    copies.reject(this.media);
    this.cue(this.media, 0);
  }

  #seek() {
    const { element } = this;
    if (element.seeking || element.readyState < HTMLMediaElement.HAVE_METADATA) return;
    if (this.#pending !== null) {
      const time = this.#pending + NUDGE;
      this.#pending = null;
      if (Math.abs(element.currentTime - time) > 0.001) {
        this.#seekBegan = performance.now();
        element.currentTime = time;
        return;
      }
    }
    if (this.settled) this.onsettle();
  }
}

/**
 * Plays the timeline. Two video decks take turns, so the next clip is already waiting on its first
 * frame when the current one ends.
 */
class Player {
  time = $state(0);
  playing = $state(false);
  readonly screens = [new Deck("video"), new Deck("video")];

  #program: Program = { video: [], audio: [], duration: 0 };
  /** The deck and segment in use now. */
  #front = $state.raw(this.screens[0]);
  #index = 0;
  /** The file that should be showing but cannot play until its copy is made. */
  waiting = $derived(this.#front.url === null ? this.#front.media : null);
  #shown: [Media, number] | null = null;
  #voices = new Map<string, Deck>();
  #lastTick = 0;

  constructor() {
    for (const deck of this.screens) {
      deck.onsettle = () => {
        if (deck !== this.#front) return;
        this.#raise();
        if (deck.seekTime > SLOW_SEEK && deck.media!.duration < LONGEST_COPY) {
          void copies.make(deck.media!);
        }
      };
    }
    // Moves onto a copy as soon as it is ready, unless that would interrupt playback.
    copies.onready = () => {
      if (this.playing) {
        if (this.waiting) this.seek(this.time);
      } else if (this.#shown) {
        this.#show(...this.#shown);
      }
    };
  }

  /** Plays an edited timeline, carrying on from the same moment. */
  load(program: Program) {
    this.#program = program;
    const kept = new Set(program.audio.map(({ id }) => id));
    for (const [id, voice] of this.#voices) {
      if (kept.has(id)) continue;
      voice.element.pause();
      voice.close();
      this.#voices.delete(id);
    }
    this.seek(this.time);
  }

  seek(time: number) {
    this.time = Math.min(Math.max(0, time), this.#program.duration);
    this.#index = this.#program.video.findLastIndex(({ at }) => at <= this.time + NUDGE);
    const segment = this.#program.video[this.#index];
    if (!segment) {
      this.#shown = null;
      for (const deck of this.screens) deck.close();
    } else {
      const media = this.#media(segment);
      // The end of the timeline shows the last frame, not the one after it.
      const last = segment.end - 1 / (media.video?.fps ?? 60);
      const target = Math.min(segment.start + this.time - segment.at, last);
      const ahead = Math.abs(this.#front.element.currentTime - target) < DRIFT;
      if (!(this.playing && this.#front.holds(media) && this.#front.settled && ahead)) {
        this.#show(media, target);
      }
      this.#front.gain = segment.gain;
      this.#prepare();
    }
    this.#syncVoices();
  }

  /** Shows a moment of a file without moving the playhead. `seek` goes back. */
  peek(media: Media, time: number) {
    this.pause();
    this.#show(media, time);
  }

  play() {
    if (!this.#program.duration || this.playing) return;
    if (this.time >= this.#program.duration - 0.05) this.seek(0);
    this.playing = true;
    this.#lastTick = performance.now();
    requestAnimationFrame(this.#tick);
  }

  pause() {
    this.playing = false;
    for (const { element } of [...this.screens, ...this.#voices.values()]) element.pause();
  }

  toggle() {
    if (this.playing) this.pause();
    else this.play();
  }

  /** Moves by whole frames of the clip under the playhead. */
  step(frames: number) {
    this.pause();
    const segment = this.#program.video[this.#index];
    const media = segment && this.#media(segment);
    const fps = media?.video?.fps ?? 30;
    const position = segment ? segment.start + this.time - segment.at : this.time;
    const next = media ? toFrame(media, position + frames / fps) : position + frames / fps;
    this.seek(this.time + next - position);
  }

  #media(segment: Segment) {
    return mediaFor(editor.project, segment);
  }

  #show(media: Media, time: number) {
    this.#shown = [media, time];
    // Another file loads on the other deck, so this one stays on screen until it is ready.
    if (!this.#front.holds(media)) this.#swap();
    this.#front.cue(media, time);
  }

  get #back() {
    return this.screens.find((deck) => deck !== this.#front)!;
  }

  #swap() {
    this.#front.element.pause();
    this.#front = this.#back;
  }

  /** Puts the front deck on top once it has a picture to show. */
  #raise() {
    for (const deck of this.screens) {
      deck.element.style.zIndex = deck === this.#front ? "1" : "0";
    }
  }

  /** Lines the next clip up on the other deck. */
  #prepare() {
    const next = this.#program.video[this.#index + 1];
    const current = this.#program.video[this.#index];
    if (this.playing && next && this.#cutsAfter(current)) {
      this.#back.cue(this.#media(next), next.start);
    }
  }

  #tick = (now: number) => {
    if (!this.playing) return;
    const segment = this.#program.video[this.#index];
    const { element } = this.#front;
    if (!segment) {
      this.time = Math.min(this.time + (now - this.#lastTick) / 1000, this.#program.duration);
      if (this.time >= this.#program.duration) this.pause();
    } else if (this.#front.settled) {
      if (element.paused && !element.ended) {
        this.#raise();
        this.#prepare();
        this.#front.play();
      }
      const played = element.ended ? Infinity : element.currentTime - segment.start;
      const left = length(segment) - played;
      this.time = segment.at + Math.min(Math.max(0, played), length(segment));
      const next = this.#back;
      if (left < HEAD_START && next.settled && next.element.paused && this.#cutsAfter(segment)) {
        next.gain = 0;
        next.play();
      }
      if (left < 0.008) this.#advance(segment);
    }
    this.#lastTick = now;
    if (this.playing) {
      this.#syncVoices();
      requestAnimationFrame(this.#tick);
    }
  };

  /** Whether the picture jumps after a segment, unlike after a plain split. */
  #cutsAfter(segment: Segment) {
    const next = this.#program.video[this.#index + 1];
    return next && (next.path !== segment.path || Math.abs(next.start - segment.end) > NUDGE);
  }

  #advance(segment: Segment) {
    const next = this.#program.video[this.#index + 1];
    if (!next) {
      this.pause();
      this.time = this.#program.duration;
      return;
    }
    const cuts = this.#cutsAfter(segment);
    this.#index += 1;
    this.time = next.at;
    if (cuts) {
      this.#swap();
      const media = this.#media(next);
      const ready = Math.abs(this.#front.element.currentTime - next.start) < DRIFT;
      if (!this.#front.holds(media) || !ready) this.#front.cue(media, next.start);
      this.#raise();
    }
    this.#front.gain = next.gain;
    this.#prepare();
  }

  /** Starts, stops and lines up the audio clips around the playhead. */
  #syncVoices() {
    // Sound waits for the picture to start moving, or it would run ahead.
    const { element } = this.#front;
    const rolling = this.playing && (!this.#program.video.length || !element.paused);
    for (const segment of this.#program.audio) {
      const position = this.time - segment.at;
      let voice = this.#voices.get(segment.id);
      if (position < -1 || position >= length(segment)) {
        voice?.element.pause();
        continue;
      }
      if (!voice) this.#voices.set(segment.id, (voice = new Deck("audio")));
      voice.gain = segment.gain;

      const media = this.#media(segment);
      const target = segment.start + Math.max(0, position);
      const lag = target - voice.element.currentTime;
      if (!voice.holds(media) || (Math.abs(lag) > DRIFT && voice.settled)) {
        voice.cue(media, target);
      } else if (!rolling || position < -HEAD_START) {
        voice.element.pause();
      } else if (voice.element.paused && voice.settled) {
        voice.play();
      } else if (Math.abs(lag) > LAG) {
        // One steady rate, because changing it every frame keeps the two from ever meeting.
        voice.element.playbackRate = lag > 0 ? 1.05 : 0.95;
      } else if (Math.abs(lag) < LAG / 4) {
        voice.element.playbackRate = 1;
      }
    }
  }
}

export const player = new Player();
