// NOTE: the error/helper line shared by <Input>, <Textarea> and <Select>. It is
// intentionally not exported from the barrel: it is the tail of a form control,
// not a primitive to compose on its own. The `id` comes from the control so it
// can point `aria-describedby` at whichever message renders — the error wins over
// the helper text, and both share one id because only one is ever in the DOM.
export function FieldMessage({
  id,
  errorMessage,
  helperText,
}: {
  id: string;
  errorMessage?: string;
  helperText?: string;
}) {
  if (errorMessage) {
    return (
      <span id={id} className="text-error mt-1 block text-xs">
        {errorMessage}
      </span>
    );
  }
  if (helperText) {
    return (
      <span id={id} className="text-text-muted mt-1 block text-xs">
        {helperText}
      </span>
    );
  }
  return null;
}
