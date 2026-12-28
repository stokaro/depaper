import type { Configuration, Setting } from './table.ts';

/** Which value of a setting counts now, and what a user has to know about the others. */
export interface State {
  /** The environment variable of the setting. */
  variable: string;
  /**
   * Where the value comes from. `options` is the field with more options on this page, and `options-outside` the
   * variable for it. Nothing for a setting without an effect.
   */
  from: 'here' | 'outside' | 'default' | 'options' | 'options-outside' | undefined;
  /** The value in the words of the API, as the next document gets it. */
  value: unknown;
  /** The variable is set, and a value that is saved here wins or would win over it. */
  isSetOutside: boolean;
  /** The variable is set, and Depaper cannot use its value. */
  isWrongOutside: boolean;
  /** The saved value is one that Depaper does not know, for example from an old installation. */
  isIgnored: boolean;
}

const sources = new Map<string, State['from']>([
  ['configuration', 'here'],
  ['environment', 'outside'],
  ['default', 'default'],
]);

export function stateOf(configuration: Configuration, name: Setting | 'app_logo'): State {
  const { settings_in_use: inUse, externally_configured_variables: outside, [name]: saved } = configuration;
  const present = inUse[name];
  if (!present) throw new Error(`The server does not know the setting ${name}`);
  const { variable, source, value, has_effect: hasEffect } = present;
  const isSet = outside.includes(variable);
  const isSavedHere = saved !== null;
  const optionsFrom = configuration.user_args === null ? 'options-outside' : 'options';
  const from = source === 'user_args' ? optionsFrom : sources.get(source ?? '');
  // A saved value hides whether the other one would be right.
  const isWrongOutside = isSet && source === 'default';
  return {
    variable,
    from,
    value,
    isSetOutside: isSet && !isWrongOutside,
    isWrongOutside,
    isIgnored: hasEffect && isSavedHere && (source === 'environment' || source === 'default'),
  };
}
