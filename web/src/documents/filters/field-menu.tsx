import { useState } from 'react';
import type { fieldFilters } from '../../custom-fields/query.ts';
import { LaterPart } from '../../parts/later-part.tsx';
import { useLanguage } from '../../text/language.tsx';
import type { ChangeFilters } from './filter-bar.tsx';
import { FieldsPopover, MenuFrame } from './menu-frame.tsx';

const loadPanel = async () => (await import('./field-panel.tsx')).FieldPanel;

export function FieldMenu({
  choice,
  onChange,
  error,
}: {
  choice: ReturnType<typeof fieldFilters>;
  onChange: ChangeFilters;
  error: unknown;
}) {
  const { text } = useLanguage();
  const [isOpen, setOpen] = useState(false);
  const label = text('title-custom-fields');
  const { names, query } = choice;
  const change = (next: string, typing = false) =>
    onChange(
      names,
      next ? { custom_field_query: next } : {},
      typing && names.length === 1 && names[0] === 'custom_field_query',
    );
  return (
    <MenuFrame
      label={label}
      says={undefined}
      isActive={names.length > 0}
      isOpen={isOpen}
      onOpenChange={setOpen}
      onClear={() => change('')}
    >
      <FieldsPopover label={label}>
        <LaterPart
          load={loadPanel}
          failedLabel={label}
          query={query}
          onChange={change}
          error={query ? error : undefined}
        />
      </FieldsPopover>
    </MenuFrame>
  );
}
