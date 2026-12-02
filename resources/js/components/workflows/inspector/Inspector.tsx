import { Button, Heading } from '@fluxui-dev/react';
import { XMarkIcon } from '@fluxui-dev/react/icons';
import { memo } from 'react';
import type { RunDetail } from '../../../contracts/spinto';
import { KindIcon } from '../KindIcon';
import { StatusWord } from '../StatusBadge';
import { entryStateLabel, entryTone, kindLabel, statusLabel, toneFor, toneText } from '../status';
import { FrontierInspector, RunInspector } from './RunInspector';
import { StepInspector } from './StepInspector';

export interface InspectorProps {
    detail: RunDetail;
    selected: string | null;
    onClose: () => void;
    now: number;
    /** Inside a modal, which brings its own heading and close button. */
    bare?: boolean;
}

/** What the selection is: an entry, the frontier, or the run itself for nothing, start or end. */
export function inspectorSubject(detail: RunDetail, selected: string | null) {
    const entry = selected ? detail.entries.find((candidate) => candidate.id === selected) : undefined;

    if (entry) return { type: 'entry' as const, entry };
    if (selected === 'run:frontier') return { type: 'frontier' as const };

    return { type: 'run' as const };
}

/** The inspector: details of the selected entry, or of the run when nothing is selected. */
export const Inspector = memo(function Inspector({ detail, selected, onClose, now, bare = false }: InspectorProps) {
    const subject = inspectorSubject(detail, selected);

    return (
        <div className="space-y-6" data-inspector={subject.type}>
            {!bare && <InspectorHeading detail={detail} selected={selected} onClose={onClose} />}
            {subject.type === 'entry' && <StepInspector detail={detail} entry={subject.entry} now={now} />}
            {subject.type === 'frontier' && <FrontierInspector detail={detail} now={now} />}
            {subject.type === 'run' && <RunInspector detail={detail} now={now} />}
        </div>
    );
});

export function InspectorHeading({ detail, selected, onClose }: { detail: RunDetail; selected: string | null; onClose?: () => void }) {
    const subject = inspectorSubject(detail, selected);
    const close = onClose && selected !== null && <Button size="sm" variant="ghost" icon={XMarkIcon} tooltip="Clear the selection (Esc)" aria-label="Clear the selection" onClick={onClose} />;

    if (subject.type === 'entry') {
        const { entry } = subject;
        const tone = entryTone(entry);

        return (
            <div className="flex items-start justify-between gap-3">
                <div className="min-w-0 space-y-1">
                    <p className="flex items-center gap-1.5 text-xs text-zinc-500 dark:text-zinc-400">
                        <KindIcon kind={entry.kind} className="size-3.5" />
                        {kindLabel(entry.kind, entry.kindRaw)}
                    </p>
                    <Heading size="lg" level={2} className="break-words">
                        {entry.name}
                    </Heading>
                    <StatusWord tone={tone} label={entryStateLabel(entry)} className={`text-sm ${toneText[tone]}`} />
                </div>
                {close}
            </div>
        );
    }

    const title = subject.type === 'frontier' ? 'Next step' : 'Run';
    const tone = toneFor(detail.run.status, detail.run.activity);

    return (
        <div className="flex items-start justify-between gap-3">
            <div className="min-w-0 space-y-1">
                <p className="text-xs text-zinc-500 dark:text-zinc-400">{subject.type === 'frontier' ? 'not recorded yet' : 'whole run'}</p>
                <Heading size="lg" level={2}>
                    {title}
                </Heading>
                {subject.type === 'run' && <StatusWord tone={tone} label={statusLabel(detail.run.status, detail.run.statusRaw)} className={`text-sm ${toneText[tone]}`} />}
            </div>
            {close}
        </div>
    );
}
