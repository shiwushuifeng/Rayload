<script setup lang="ts">
/** @fileoverview Determinate and indeterminate progress bar that animates only on the compositor.
 *
 * The fill is scaled, never resized: a width or max-width change re-lays out
 * and repaints the list on every frame of its transition, and an endless
 * sweep keeps doing so for every active download (#799).
 */
import { computed, onBeforeUnmount, ref, watch } from 'vue'

const props = withDefaults(
  defineProps<{
    /** 0–100 */
    percentage: number
    color?: string
    height?: number
    /** Adds the moving sheen that marks a download still in flight. */
    active?: boolean
    /** Uses a Material Design 3 dual-bar sweep when total length is unknown. */
    indeterminate?: boolean
  }>(),
  { color: 'var(--m3-primary)', height: 6, active: false, indeterminate: false },
)

const ratio = computed(() => Math.min(Math.max(props.percentage, 0), 100) / 100)
const celebrating = ref(false)
let celebrateTimer: ReturnType<typeof setTimeout> | undefined

function clearCelebrateTimer() {
  if (celebrateTimer !== undefined) {
    clearTimeout(celebrateTimer)
    celebrateTimer = undefined
  }
}

function endCelebration() {
  clearCelebrateTimer()
  celebrating.value = false
}

watch(ratio, (next, prev) => {
  if (props.indeterminate) {
    endCelebration()
    return
  }
  if (next >= 1 && prev < 1 && (prev > 0 || props.active)) {
    clearCelebrateTimer()
    celebrating.value = true
    celebrateTimer = setTimeout(endCelebration, 750)
  } else if (next < 1 && celebrating.value) {
    endCelebration()
  }
})

watch(
  () => props.indeterminate,
  (value) => {
    if (value) endCelebration()
  },
)

onBeforeUnmount(clearCelebrateTimer)
</script>

<template>
  <div
    class="linear-progress"
    :class="{
      'linear-progress--active': active && !indeterminate,
      'linear-progress--indeterminate': indeterminate,
      'linear-progress--celebrate': celebrating,
    }"
    role="progressbar"
    aria-valuemin="0"
    aria-valuemax="100"
    :aria-valuenow="indeterminate ? undefined : Math.round(ratio * 100)"
    :style="{ height: `${height}px`, '--progress-color': color }"
  >
    <div class="linear-progress__reveal">
      <template v-if="!indeterminate">
        <div class="linear-progress__fill" :style="{ transform: `scaleX(${ratio})` }">
          <span class="linear-progress__sheen" aria-hidden="true" />
        </div>
        <span v-if="celebrating" class="linear-progress__gleam" aria-hidden="true" @animationend="endCelebration" />
      </template>
      <template v-else>
        <div class="linear-progress__indeterminate linear-progress__indeterminate--primary" aria-hidden="true" />
        <div class="linear-progress__indeterminate linear-progress__indeterminate--secondary" aria-hidden="true" />
      </template>
    </div>
  </div>
</template>

<style scoped>
.linear-progress {
  /* Track: a quiet inset rail so the colored fill reads as the only raised part. */
  position: relative;
  overflow: hidden;
  border-radius: 999px;
  background: color-mix(in srgb, var(--m3-outline-variant) 70%, transparent);
  box-shadow: inset 0 1px 1px color-mix(in srgb, var(--m3-on-surface) 8%, transparent);
  contain: strict;
  width: 100%;
  --progress-color: var(--m3-primary);
}
.linear-progress__reveal {
  position: absolute;
  inset: 0;
  border-radius: inherit;
  transform-origin: 0 50%;
  animation: linear-progress-enter 480ms cubic-bezier(0.22, 1, 0.36, 1) both;
}
@keyframes linear-progress-enter {
  from {
    opacity: 0.45;
    transform: scaleX(0);
  }
  to {
    opacity: 1;
    transform: scaleX(1);
  }
}
.linear-progress__fill {
  position: absolute;
  inset: 0;
  overflow: hidden;
  border-radius: inherit;
  transform-origin: 0 50%;
  /* Gradient keeps the hue legible while giving the bar depth. */
  background: linear-gradient(
    90deg,
    color-mix(in srgb, var(--progress-color) 78%, var(--m3-surface-container)) 0%,
    var(--progress-color) 62%,
    color-mix(in srgb, var(--progress-color) 82%, var(--m3-on-surface)) 100%
  );
  transition:
    transform var(--task-motion-progress) var(--task-motion-ease),
    background-color var(--task-motion-state) var(--task-motion-ease);
}
/* Inner highlight along the top edge. */
.linear-progress__fill::after {
  content: '';
  position: absolute;
  inset: 1px 1px auto;
  height: 42%;
  border-radius: 999px;
  background: linear-gradient(180deg, color-mix(in srgb, var(--m3-on-surface) 14%, transparent), transparent);
  pointer-events: none;
}
.linear-progress__sheen {
  position: absolute;
  inset: 0;
  background: linear-gradient(
    105deg,
    transparent 0%,
    color-mix(in srgb, var(--m3-on-primary) 20%, transparent) 28%,
    color-mix(in srgb, var(--m3-on-primary) 52%, transparent) 50%,
    color-mix(in srgb, var(--m3-on-primary) 20%, transparent) 72%,
    transparent 100%
  );
  opacity: 0;
  pointer-events: none;
  will-change: transform;
}
.linear-progress--active .linear-progress__sheen {
  opacity: 1;
  animation: linear-progress-sheen 1.5s cubic-bezier(0.4, 0, 0.2, 1) infinite;
}
@keyframes linear-progress-sheen {
  from {
    transform: translate3d(-100%, 0, 0);
  }
  to {
    transform: translate3d(100%, 0, 0);
  }
}
.linear-progress__gleam {
  position: absolute;
  inset: 0;
  border-radius: inherit;
  background: linear-gradient(
    105deg,
    transparent 0%,
    color-mix(in srgb, var(--m3-on-primary) 26%, transparent) 30%,
    color-mix(in srgb, var(--m3-on-primary) 64%, transparent) 50%,
    color-mix(in srgb, var(--m3-on-primary) 26%, transparent) 70%,
    transparent 100%
  );
  pointer-events: none;
  will-change: transform, opacity;
  animation: linear-progress-gleam 680ms cubic-bezier(0.2, 0, 0, 1) forwards;
}
@keyframes linear-progress-gleam {
  0% {
    opacity: 0.9;
    transform: translate3d(-100%, 0, 0);
  }
  100% {
    opacity: 0;
    transform: translate3d(100%, 0, 0);
  }
}
.linear-progress__indeterminate {
  position: absolute;
  inset: 0;
  border-radius: inherit;
  transform-origin: 0 50%;
  background: linear-gradient(
    90deg,
    color-mix(in srgb, var(--progress-color) 78%, var(--m3-surface-container)) 0%,
    var(--progress-color) 62%,
    color-mix(in srgb, var(--progress-color) 82%, var(--m3-on-surface)) 100%
  );
  will-change: transform;
}
.linear-progress__indeterminate--primary {
  animation: linear-progress-indeterminate-primary 2s cubic-bezier(0.65, 0.815, 0.735, 0.395) infinite both;
}
.linear-progress__indeterminate--secondary {
  animation: linear-progress-indeterminate-secondary 2s cubic-bezier(0.165, 0.84, 0.44, 1) 1.15s infinite both;
}
@keyframes linear-progress-indeterminate-primary {
  0% {
    transform: translate3d(-35%, 0, 0) scaleX(0.08);
  }
  60% {
    transform: translate3d(25%, 0, 0) scaleX(0.65);
  }
  100% {
    transform: translate3d(100%, 0, 0) scaleX(0.2);
  }
}
@keyframes linear-progress-indeterminate-secondary {
  0% {
    transform: translate3d(-100%, 0, 0) scaleX(0.15);
  }
  50% {
    transform: translate3d(15%, 0, 0) scaleX(0.45);
  }
  100% {
    transform: translate3d(100%, 0, 0) scaleX(0.1);
  }
}
@media (prefers-reduced-motion: reduce) {
  .linear-progress__reveal,
  .linear-progress--active .linear-progress__sheen,
  .linear-progress__gleam,
  .linear-progress__indeterminate--primary,
  .linear-progress__indeterminate--secondary {
    animation: none;
  }
  .linear-progress--active .linear-progress__sheen,
  .linear-progress__gleam {
    opacity: 0;
  }
  .linear-progress__fill {
    transition: none;
  }
}
</style>
