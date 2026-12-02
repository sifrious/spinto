import { Separator as BaseSeparator } from '@base-ui/react/separator';
import { cn } from './utils';

export type SeparatorProps = { variant?: 'default' | 'subtle'; orientation?: 'horizontal' | 'vertical'; className?: string };

export function Separator({ variant = 'default', orientation = 'horizontal', className }: SeparatorProps) {
    return (
        <BaseSeparator
            orientation={orientation}
            data-ui-separator=""
            className={cn(
                'shrink-0 border-0',
                orientation === 'horizontal' ? 'h-px w-full' : 'w-px self-stretch',
                variant === 'subtle' ? 'bg-zinc-800/5 dark:bg-white/10' : 'bg-zinc-800/15 dark:bg-white/20',
                className,
            )}
        />
    );
}
