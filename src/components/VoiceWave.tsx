// Each ribbon repeats exactly once per animation cycle. Build the curves once,
// then let the compositor move the groups independently of microphone events.
function ribbon(period: number, height: number) {
  return Array.from({ length: 15 }, (_, i) => {
    const t = i / 14;
    const amplitude = height * (1 - 0.65 * t);
    const quarter = period / 4;
    const offset = (t - 0.5) * period * 0.19;
    const segments = Array.from({ length: 5 }, () =>
      `c ${quarter} ${-amplitude} ${quarter} ${-amplitude} ${2 * quarter} 0` +
      `s ${quarter} ${amplitude} ${2 * quarter} 0`
    ).join(" ");
    return (
      <path key={i} d={`M${offset - 2 * period} 58 ${segments}`}
        strokeWidth={i === 0 ? 2 : 1}
        opacity={i === 0 ? 0.9 : 0.12 + 0.16 * (1 - t)} />
    );
  });
}

const lagoon = ribbon(320, 40);
const aqua = ribbon(260, 32);
const sky = ribbon(410, 24);

export function VoiceWave({ level, recording }: { level: number; recording: boolean }) {
  const amplitude = recording ? 0.68 + Math.min(1, Math.max(0, level) * 3) : 0.88;
  return (
    <div className="ribbon-wrap" aria-hidden="true">
      <svg viewBox="0 0 460 116" preserveAspectRatio="none" fill="none"
        style={{ transform: `scaleY(${amplitude})` }}>
        <g className="ribbon-a" stroke="var(--teal)">{lagoon}</g>
        <g className="ribbon-b" stroke="var(--aqua)">{aqua}</g>
        <g className="ribbon-c" stroke="var(--teal-bright)">{sky}</g>
      </svg>
    </div>
  );
}
