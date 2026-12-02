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
    /** The same visualization top to bottom, offered as well: the graph, for a narrow page or a document. */
    down?: () => Image;
};

/**
 * A small menu beside a visualization that saves it as an SVG file, which follows the reader's light or dark setting,
 * or as a light PNG at twice its size (SPEC R82).
 */
export function ImageMenu({ what, label, image, down }: ImageMenuProps) {
    const name = (drawn: Image, file: string, extension: 'svg' | 'png') => imageName(file, drawn.meta.source, drawn.meta.readAt ?? '', extension);

    const svg = (draw: () => Image, file: string) => {
        const drawn = draw();
        saveSvg(imageFile(drawn), name(drawn, file, 'svg'));
    };

    const png = async (draw: () => Image, file: string) => {
        const drawn = draw();

        try {
            await savePng(imageFile(drawn, LIGHT_CSS), name(drawn, file, 'png'));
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
                <Dropdown.Item icon={CodeBracketIcon} onClick={() => svg(image, what)}>
                    Download SVG
                </Dropdown.Item>
                <Dropdown.Item icon={PhotoIcon} onClick={() => void png(image, what)}>
                    Download PNG (2×)
                </Dropdown.Item>
                {down && (
                    <>
                        <Dropdown.Item icon={CodeBracketIcon} onClick={() => svg(down, `${what}-down`)}>
                            Download SVG, top to bottom
                        </Dropdown.Item>
                        <Dropdown.Item icon={PhotoIcon} onClick={() => void png(down, `${what}-down`)}>
                            Download PNG (2×), top to bottom
                        </Dropdown.Item>
                    </>
                )}
            </Dropdown.Menu>
        </Dropdown>
    );
}
