/** Two tiny synthesized sounds; no audio files. Created on first use, which always follows a click or a setting. */
let context: AudioContext | null = null

function tone(frequencies: readonly number[], step: number, volume: number): void {
  try {
    context ??= new AudioContext()
    const start = context.currentTime
    frequencies.forEach((frequency, index) => {
      const osc = context!.createOscillator()
      const gain = context!.createGain()
      const at = start + index * step
      osc.type = 'sine'
      osc.frequency.value = frequency
      gain.gain.setValueAtTime(0, at)
      gain.gain.linearRampToValueAtTime(volume, at + 0.015)
      gain.gain.exponentialRampToValueAtTime(0.0001, at + step + 0.12)
      osc.connect(gain).connect(context!.destination)
      osc.start(at)
      osc.stop(at + step + 0.15)
    })
  } catch { /* no audio device: stay quiet */ }
}

export const companionSounds = {
  needs: (): void => tone([660, 880], 0.09, 0.05),
  done: (): void => tone([523, 659, 784], 0.08, 0.04)
}
