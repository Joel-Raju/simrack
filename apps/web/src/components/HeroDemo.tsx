"use client";

import { useState } from "react";

import styles from "./HeroDemo.module.css";

const RAM_MIN = 2;
const RAM_MAX = 16;

export function HeroDemo() {
  const [booted, setBooted] = useState(false);
  const [dark, setDark] = useState(true);
  const [ram, setRam] = useState(6);
  const [pressed, setPressed] = useState(false);

  function pressStart() {
    setPressed(true);
  }

  function pressEnd() {
    setPressed(false);
  }

  function toggleBoot() {
    setBooted((value) => !value);
  }

  return (
    <section className={styles.demo} aria-label="Interactive SimRack console demo">
      <header className={styles.top}>
        <span className={styles.brand}>SimRack</span>
        <span className={styles.state} role="status" aria-live="polite">
          <span className={styles.led} data-booted={booted} aria-hidden="true" />
          {booted ? "Booted" : "Shut down"}
        </span>
      </header>

      <div className={styles.device}>
        <div className={styles.screen} data-dark={dark} aria-hidden="true">
          <span className={styles.screenName}>Pixel 9a</span>
          <span className={styles.screenState}>{booted ? "Android 16" : "Waiting"}</span>
          <span className={styles.grille} />
        </div>
        <div className={styles.meta}>
          <span>Pixel 9a</span>
          <span>{ram} GB RAM</span>
        </div>
      </div>

      <div className={styles.controls}>
        <button
          type="button"
          className={styles.key}
          data-pressed={pressed}
          aria-pressed={booted}
          aria-label={
            booted ? "BOOT press, shut down Pixel 9a" : "BOOT press, boot Pixel 9a"
          }
          onPointerDown={pressStart}
          onPointerUp={pressEnd}
          onPointerLeave={pressEnd}
          onPointerCancel={pressEnd}
          onKeyDown={(event) => {
            if (event.key === " " || event.key === "Enter") {
              pressStart();
            }
          }}
          onKeyUp={(event) => {
            if (event.key === " " || event.key === "Enter") {
              pressEnd();
            }
          }}
          onBlur={pressEnd}
          onClick={toggleBoot}
        >
          <span className={styles.keyCap}>BOOT</span>{" "}
          <span className={styles.keyHint}>press</span>
        </button>

        <label className={styles.switchRow}>
          <span>Dark display</span>
          <span className={styles.switch}>
            <input
              type="checkbox"
              checked={dark}
              onChange={(event) => setDark(event.target.checked)}
            />
            <span className={styles.track} aria-hidden="true">
              <span className={styles.knob} />
            </span>
          </span>
        </label>

        <label className={styles.sliderRow}>
          <span className={styles.sliderLabel}>
            RAM <span className={styles.value}>{ram} GB</span>
          </span>
          <input
            type="range"
            min={RAM_MIN}
            max={RAM_MAX}
            step={1}
            value={ram}
            aria-valuetext={`${ram} gigabytes`}
            onChange={(event) => setRam(Number(event.target.value))}
          />
        </label>
      </div>
    </section>
  );
}
