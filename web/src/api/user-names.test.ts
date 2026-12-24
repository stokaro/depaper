import { expect, test } from 'vitest';
import { namesOfUsers } from './user-names.ts';

const names = (...users: Omit<Parameters<typeof namesOfUsers>[0][number], 'id'>[]) =>
  [...namesOfUsers(users.map((user, id) => ({ ...user, id }))).values()].map(({ name }) => name);

test('a user has the full name, or the user name without one', () => {
  expect(names({ username: 'anna', first_name: 'Anna', last_name: 'Example' }, { username: 'bert' })).toEqual(
    ['Anna Example', 'bert'],
  );
});

test('users with the same name also show their user names', () => {
  const users = [
    { username: 'anna', first_name: 'Anna' },
    { username: 'aberg', first_name: 'Anna' },
    { username: 'Anna' },
    { username: 'bert', first_name: '', last_name: 'Berg' },
  ];
  expect(names(...users)).toEqual(['Anna (anna)', 'Anna (aberg)', 'Anna', 'Berg']);
});
