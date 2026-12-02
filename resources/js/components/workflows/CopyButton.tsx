import { Button, toast } from '@fluxui-dev/react';
import { CheckIcon, DocumentDuplicateIcon } from '@fluxui-dev/react/icons';
import { useEffect, useState } from 'react';

/** Copies text, falling back to a hidden textarea where the Clipboard API isn't allowed. */
export async function copyText(text: string): Promise<boolean> {
    try {
        if (navigator.clipboard && window.isSecureContext) {
            await navigator.clipboard.writeText(text);

            return true;
        }
    } catch {
        // Fall through to the textarea.
    }

    const area = document.createElement('textarea');

    area.value = text;
    area.setAttribute('readonly', '');
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.appendChild(area);
    area.select();

    try {
        return document.execCommand('copy');
    } catch {
        return false;
    } finally {
        area.remove();
    }
}

/** An icon button that copies `text`, named by its tooltip, such as "Copy run ID". */
export function CopyButton({ text, label, className }: { text: string; label: string; className?: string }) {
    const [copied, setCopied] = useState(false);

    useEffect(() => {
        if (!copied) return;

        const timer = window.setTimeout(() => setCopied(false), 1500);

        return () => window.clearTimeout(timer);
    }, [copied]);

    return (
        <Button
            size="xs"
            variant="ghost"
            icon={copied ? CheckIcon : DocumentDuplicateIcon}
            tooltip={copied ? 'Copied' : label}
            aria-label={label}
            className={className}
            onClick={async () => {
                if (await copyText(text)) setCopied(true);
                else toast('Copy failed', 'Select the text and copy it by hand.', { variant: 'warning' });
            }}
        />
    );
}
