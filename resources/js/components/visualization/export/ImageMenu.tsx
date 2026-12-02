import { Button, Dropdown, toast } from '@fluxui-dev/react';
import { CodeBracketIcon, PhotoIcon } from '@fluxui-dev/react/icons';
import { imageName, savePng, saveSvg } from './download';
import { type Image, imageFile } from './images';
import { LIGHT_CSS } from './standalone';

export type ImageMenuProps = {
    /** What the image shows, for the file name: `graph`, `timeline`, `attempts`. */
    what: string;
    /** What the image shows, in words, for the button's accessible name: "execution graph". */
    label: string;
    /** Draws the image when it is asked for, so a page that never exports draws nothing. */
    image: () => Image;
};

/**
 * A small menu beside a visualization that saves it as an SVG file, which follows the reader's light or dark setting,
 * or as a light PNG at twice its size (SPEC R82).
 */
export function ImageMenu({ what, label, image }: ImageMenuProps) {
    const name = (drawn: Image, extension: 'svg' | 'png') => imageName(what, drawn.meta.source, drawn.meta.readAt ?? '', extension);

    const svg = () => {
        const drawn = image();
        saveSvg(imageFile(drawn), name(drawn, 'svg'));
    };

    const png = async () => {
        const drawn = image();

        try {
            await savePng(imageFile(drawn, LIGHT_CSS), name(drawn, 'png'));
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
                <Dropdown.Item icon={CodeBracketIcon} onClick={svg}>
                    Download SVG
                </Dropdown.Item>
                <Dropdown.Item icon={PhotoIcon} onClick={() => void png()}>
                    Download PNG (2×)
                </Dropdown.Item>
            </Dropdown.Menu>
        </Dropdown>
    );
}
