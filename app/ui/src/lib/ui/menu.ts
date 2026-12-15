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
  /** A group header over the items after it: shown, never highlighted or picked. */
  heading?: boolean;
  /** The current choice: a check mark before the label. Any item with `checked` set gives every row the mark's room. */
  checked?: boolean;
  /** A class of the row, such as a method colour (`m-post`). */
  class?: string;
}
