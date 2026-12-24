let ctx: AudioContext | null = null

function audioCtor(): typeof AudioContext | null {
  return window.AudioContext || (window as any).webkitAudioContext || null
}

// Call from a user gesture (e.g. sending a prompt) so the completion ding is allowed to play later.
export function primeAudio() {
  try {
    const AC = audioCtor()
    if (!AC) return
    if (!ctx) ctx = new AC()
    if (ctx.state === 'suspended') void ctx.resume()
  } catch {
    /* ignore */
  }
}

// Soft two-note completion chime, synthesized with Web Audio (no external asset needed).
export function playDoneDing() {
  try {
    const AC = audioCtor()
    if (!AC) return
    if (!ctx) ctx = new AC()
    if (ctx.state === 'suspended') void ctx.resume()
    const now = ctx.currentTime
    const master = ctx.createGain()
    master.gain.value = 0.14
    master.connect(ctx.destination)
    const notes = [
      { freq: 880, at: 0, dur: 0.22 },
      { freq: 1318.51, at: 0.1, dur: 0.42 },
    ]
    for (const note of notes) {
      const osc = ctx.createOscillator()
      const gain = ctx.createGain()
      osc.type = 'sine'
      osc.frequency.setValueAtTime(note.freq, now + note.at)
      gain.gain.setValueAtTime(0.0001, now + note.at)
      gain.gain.exponentialRampToValueAtTime(0.9, now + note.at + 0.015)
      gain.gain.exponentialRampToValueAtTime(0.0001, now + note.at + note.dur)
      osc.connect(gain)
      gain.connect(master)
      osc.start(now + note.at)
      osc.stop(now + note.at + note.dur + 0.05)
    }
  } catch {
    /* audio not available */
  }
}
