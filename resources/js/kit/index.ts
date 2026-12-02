/*
 * Spinto's own UI components: small, MIT-licensed parts of this crate, built on Base UI's unstyled, accessible
 * primitives (MIT), Heroicons (MIT) and Tailwind. They keep the look the dashboard was designed with, in light and dark.
 */
export { type Appearance, APPEARANCE_KEY, setAppearance, useAppearance } from './appearance';
export { Badge, type BadgeColor, type BadgeProps } from './badge';
export { Breadcrumbs } from './breadcrumbs';
export { Button, type ButtonProps } from './button';
export { Callout, type CalloutProps } from './callout';
export { Dropdown } from './dropdown';
export { Checkbox, Input, Radio, Select } from './forms';
export { Icon, type IconComponent, type IconVariant } from './icon';
export { Modal, type ModalProps } from './modal';
export { UiProvider } from './provider';
export { Separator } from './separator';
export { Header, Main, Navlist, Sidebar } from './sidebar';
export { Skeleton } from './skeleton';
export { Table } from './table';
export { toast, type ToastOptions } from './toast';
export { Tooltip, type TooltipProps } from './tooltip';
export { Heading, Text } from './typography';
export { cn } from './utils';
