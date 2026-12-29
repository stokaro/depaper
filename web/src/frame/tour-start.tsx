import { useContext } from 'react';
import { RefusableButton } from '../parts/button.tsx';
import { useLanguage } from '../text/language.tsx';
import { ShowGuide } from './guide.ts';

const load = async () => (await import('./tour.tsx')).Tour;

export function TourButton({ hasChanges }: { hasChanges?: boolean }) {
  const { text } = useLanguage();
  const show = useContext(ShowGuide);
  return (
    <RefusableButton
      onPress={() => show({ load, tour: true })}
      reason={hasChanges ? text('tour-unsaved') : undefined}
    >
      {text('tour-start')}
    </RefusableButton>
  );
}
