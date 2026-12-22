import { describe, expect, it } from 'vitest';
import { isAccepted } from './check-licenses.ts';

describe('the license check', () => {
  it('accepts permissive licenses and a choice that contains one', () => {
    expect(isAccepted('react', 'MIT')).toBe(true);
    expect(isAccepted('some-package', '(MIT OR GPL-3.0)')).toBe(true);
  });

  it('refuses copyleft and unknown licenses', () => {
    for (const license of ['GPL-3.0', 'MPL-2.0', 'MIT AND GPL-3.0', 'Unknown', 'SEE LICENSE IN LICENSE']) {
      expect(isAccepted('some-package', license)).toBe(false);
    }
  });

  it('accepts the Open Font License only for fonts', () => {
    expect(isAccepted('@fontsource-variable/commissioner', 'OFL-1.1')).toBe(true);
    expect(isAccepted('some-package', 'OFL-1.1')).toBe(false);
  });
});
