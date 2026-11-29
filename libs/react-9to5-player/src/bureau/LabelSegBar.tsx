import type { LabelSeg } from '../state/labels';

/** Teal start / mid / end bar for a spanned label. */
export function LabelSegBar({ seg }: { seg: LabelSeg }) {
  return (
    <div className={`dh-label-seg dh-label-seg-${seg.role}`}>
      {(seg.role === 'start' || seg.role === 'single') && (
        <>
          {seg.name}
        </>
      )}
    </div>
  );
}
