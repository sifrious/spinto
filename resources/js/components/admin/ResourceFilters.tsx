import { Button, Input, Select } from '@fluxui-dev/react';
import { MagnifyingGlassIcon, XMarkIcon } from '@fluxui-dev/react/icons';
import { usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import type { Filter } from '../../contracts/spinto';
import { applyFilters } from './query';

export type ResourceFiltersProps = {
    filters: Filter[];
    /** Names the filter group for screen readers, such as "Filter runs". */
    label: string;
    /** What the search box matches, such as "Run ID prefix or attribute value". */
    searchPlaceholder?: string;
};

/**
 * A table's filters as Flux controls. Each one writes its value to the URL's query string through an Inertia visit, so
 * the server filters, and a filtered URL can be bookmarked or shared.
 */
export function ResourceFilters({ filters, label, searchPlaceholder }: ResourceFiltersProps) {
    const { url } = usePage();
    const active = filters.filter((filter) => filter.value !== null && filter.value !== '');

    if (filters.length === 0) return null;

    return (
        <div role="search" aria-label={label} className="mb-4 flex flex-wrap items-end gap-3">
            {filters.map((filter) =>
                filter.kind === 'search' ? (
                    <SearchFilter key={filter.key} filter={filter} url={url} placeholder={searchPlaceholder} />
                ) : (
                    <div key={filter.key} className="w-[calc(50%-0.375rem)] min-[480px]:w-44">
                        <Select
                            size="sm"
                            label={filter.label}
                            name={filter.key}
                            value={filter.value ?? ''}
                            onValueChange={(value) => applyFilters(url, { [filter.key]: value || null })}
                        >
                            <Select.Option value="">{anyLabel(filter)}</Select.Option>
                            {filter.options.map((option) => (
                                <Select.Option key={option.value} value={option.value}>
                                    {option.count === null ? option.label : `${option.label} (${option.count})`}
                                </Select.Option>
                            ))}
                            {filter.value && !filter.options.some((option) => option.value === filter.value) && (
                                <Select.Option value={filter.value}>{filter.value}</Select.Option>
                            )}
                        </Select>
                    </div>
                ),
            )}

            {active.length > 0 && (
                <Button
                    size="sm"
                    variant="ghost"
                    icon={XMarkIcon}
                    onClick={() => applyFilters(url, Object.fromEntries(active.map((filter) => [filter.key, null])))}
                >
                    Clear filters
                </Button>
            )}
        </div>
    );
}

function anyLabel(filter: Filter): string {
    switch (filter.key) {
        case 'range':
            return 'Any time';
        case 'status':
            return 'Any status';
        case 'workflow':
            return 'Any workflow';
        default:
            return `Any ${filter.label.toLowerCase()}`;
    }
}

function SearchFilter({ filter, url, placeholder }: { filter: Filter; url: string; placeholder?: string | undefined }) {
    const [term, setTerm] = useState(filter.value ?? '');
    const committed = useRef(filter.value ?? '');

    // The server's value wins when it changes from elsewhere, such as "Clear filters" or the back button.
    useEffect(() => {
        committed.current = filter.value ?? '';
        setTerm(filter.value ?? '');
    }, [filter.value]);

    useEffect(() => {
        if (term.trim() === committed.current) return;

        const timer = setTimeout(() => {
            committed.current = term.trim();
            applyFilters(url, { [filter.key]: term.trim() || null }, { replace: true });
        }, 300);

        return () => clearTimeout(timer);
    }, [term, filter.key, url]);

    return (
        <div className="w-full min-w-56 flex-1 sm:max-w-sm">
            <Input
                type="search"
                size="sm"
                label={filter.label}
                name={filter.key}
                icon={MagnifyingGlassIcon}
                placeholder={placeholder}
                value={term}
                onChange={(event) => setTerm(event.currentTarget.value)}
                onKeyDown={(event) => {
                    if (event.key === 'Enter') {
                        committed.current = term.trim();
                        applyFilters(url, { [filter.key]: term.trim() || null }, { replace: true });
                    }
                }}
                autoComplete="off"
                spellCheck={false}
            />
        </div>
    );
}
