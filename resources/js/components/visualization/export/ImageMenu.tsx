import { Button, Dropdown, toast } from '@fluxui-dev/react';
import { CodeBracketIcon, PhotoIcon } from '@fluxui-dev/react/icons';
import { imageName, savePng, saveSvg } from './image';

export type ImageMenuProps = {
    /** What the image shows, for the file name: `graph`, `timeline`, `attempts`. */
    what: string;
    /** What the image shows, in words, for the button's accessible name: "execution graph". */
    label: string;
    /** The run or record the image belongs to, for the file name. */
    subject: string;
    readAt: string;
    /** Draws the image when it is asked for, so a page that never exports draws nothing. */
    svg: () => string;
};

/** A small menu beside a visualization that saves it as an SVG or as a PNG at twice its size (SPEC R82). */
export function ImageMenu({ what, label, subject, readAt, svg }: ImageMenuProps) {
    const png = async () => {
        try {
            await savePng(svg(), imageName(what, subject, readAt, 'png'));
        } catch (error) {
            toast({
                variant: 'danger',
                heading: 'The PNG couldn’t be made',
                text: error instanceof Error ? error.message : 'The browser refused to draw the image.',
            });
        }
    };

    return (
        <Dropdown align="end" data-image-menu={what}>
            <Dropdown.Trigger>
                <Button size="xs" variant="ghost" icon={PhotoIcon} aria-label={`Save the ${label} as an image`} className="print:hidden">
                    Image
                </Button>
            </Dropdown.Trigger>
            <Dropdown.Menu>
                <Dropdown.Item icon={CodeBracketIcon} onClick={() => saveSvg(svg(), imageName(what, subject, readAt, 'svg'))}>
                    Download SVG
                </Dropdown.Item>
                <Dropdown.Item icon={PhotoIcon} onClick={() => void png()}>
                    Download PNG (2×)
                </Dropdown.Item>
            </Dropdown.Menu>
        </Dropdown>
    );
}
