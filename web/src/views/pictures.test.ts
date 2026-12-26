import { expect, it } from 'vitest';
import description from '../../api/description.json' with { type: 'json' };
import { pictureNames, pictureOf, pictures } from './pictures.ts';

it('there is one picture for each name of the server', () => {
  const { properties } = description.components.schemas.SavedViewRequest;
  expect(pictureNames).toEqual(properties.icon.enum);
  expect(new Set(Object.values(pictures)).size).toBe(pictureNames.length);
});

it('an unknown name gets the usual picture', () => {
  expect(pictureOf('something-new')).toBe(pictures.funnel);
  expect(pictureOf('constructor')).toBe(pictures.funnel);
});
