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
  /** Extra class of the row, such as a method colour (`m-get`). */
  class?: string;
  /** A pick list marks its current item: `true` draws the check, `false` keeps its room empty. */
  checked?: boolean;
}
