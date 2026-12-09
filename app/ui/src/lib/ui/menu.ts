/** One entry of a `Menu`: `id` is unique in the list (and the option's element id). */
export interface MenuItem {
  id: string;
  /** Already translated. */
  label: string;
  /** Trailing hint, such as a shortcut. */
  hint?: string;
  disabled?: boolean;
  /** Test id of the option element. */
  testid?: string;
}
