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

  it('reads brackets, and AND before OR', () => {
    const licenses = {
      '(MIT OR GPL-3.0-only) AND LGPL-3.0-only': false,
      '(MIT OR GPL-3.0-only) AND (LGPL-3.0-only OR ISC)': true,
      'GPL-3.0-only AND MIT OR ISC': true,
      'MIT AND (GPL-3.0-only OR (ISC AND LGPL-3.0-only))': false,
      '((MIT))': true,
      'MIT GPL-3.0-only': false,
      '(MIT': false,
      'MIT OR': false,
      'MIT OR )': false,
      '': false,
    };
    for (const [license, accepted] of Object.entries(licenses)) {
      expect(isAccepted('some-package', license), license).toBe(accepted);
    }
  });

  it('accepts the Open Font License only for fonts', () => {
    expect(isAccepted('@fontsource-variable/commissioner', 'OFL-1.1')).toBe(true);
    expect(isAccepted('some-package', 'OFL-1.1')).toBe(false);
  });
});
