import {
  cloneElement,
  isValidElement,
  type ReactNode,
  useId,
  useMemo,
} from "react";
import { cn } from "@/client/lib/utils";
import {
  FormFieldContext,
  type FormFieldContextValue,
  mergeDescribedBy,
} from "./FormFieldContext";
import { HelpPopover } from "./HelpPopover";

// NOTE: a native control passed straight in (`<FormField><input /></FormField>`)
// cannot read FormFieldContext, so everything the context carries would be
// decorative: the message would be announced nowhere, and `required`/`invalid`
// would exist only as pixels. Inject it into the element instead.
//
// Restricted to these three tags on purpose. A native wrapper (`<div>`) would
// take `required` as an invalid DOM attribute, and a COMPOSITE child is either
// one of our controls, which reads the context and merges it with its own
// props, or something that owns its accessibility itself.
const NATIVE_CONTROLS = new Set(["input", "select", "textarea"]);

function wireNativeControl(children: ReactNode, field: FormFieldContextValue) {
  if (!isValidElement(children)) return children;
  if (typeof children.type !== "string") return children;
  if (!NATIVE_CONTROLS.has(children.type)) return children;
  const own = children.props as {
    id?: string;
    "aria-labelledby"?: string;
    "aria-describedby"?: string;
    "aria-invalid"?: boolean | string;
    required?: boolean;
  };
  return cloneElement(children, {
    id: own.id ?? field.controlId,
    "aria-labelledby": mergeDescribedBy(
      field.labelledById,
      own["aria-labelledby"],
    ),
    "aria-describedby": mergeDescribedBy(
      field.describedById,
      own["aria-describedby"],
    ),
    "aria-invalid": field.invalid || own["aria-invalid"],
    required: own.required ?? field.required,
  } as Partial<typeof own>);
}

// NOTE: as a constant, not JSX text — the noJsxLiterals rule treats a bare glyph in
// markup as untranslated copy. It is aria-hidden anyway: the requirement reaches
// assistive tech through the control's own `required` attribute, which this field
// hands down via context (see FormFieldContext).
const REQUIRED_MARK = "*";

interface FormFieldProps {
  label: ReactNode;
  children: ReactNode;
  helperText?: ReactNode;
  error?: string | null;
  required?: boolean;
  className?: string;
  // NOTE: for a field whose children are NOT a single focusable control (a row of
  // buttons, several inputs, a list with an "Add" action). See the note below.
  group?: boolean;
  // NOTE: what the field's choice means, behind a `?` beside the title (docs/help-and-tooltips.md).
  // `helpLabel` says what the help is about when `label` is not a string.
  help?: ReactNode;
  helpLabel?: string;
  // NOTE: a button that acts on the control (Look up, Add), laid beside it. See the note below.
  action?: ReactNode;
}

// Label + control + (error | helper text) stack. By default the whole thing is a
// <label>, so clicking the text focuses the control inside it (Input, Textarea and
// Select all forward to a real element).
//
// NOTE: two halves of the same problem, both solved through FormFieldContext.
// The accessible-name algorithm walks the whole <label> subtree, so anything
// rendered next to the control is read as part of the field's NAME. So (1) this
// field's own message renders OUTSIDE the label and the control points
// aria-describedby at it, and (2) the control points aria-labelledby at the label
// text, which pins its name to exactly that and keeps a message the control
// renders ITSELF (its own `helperText`/`errorMessage`, which is inside the label
// because the control is) out of the name. Either one alone leaves a way for a
// validation message to rename the field instead of describing it. The same
// context carries `required`/`invalid` down.
//
// NOTE: pass `group` when the children are not one focusable control. A <label>
// forwards a click on its text to the FIRST focusable descendant, so on a field
// holding a list plus an "Add" button, clicking the title would add a row. `group`
// renders a <div role="group"> with the title as a plain <span> linked through
// aria-labelledby: the grouping is still announced, the click does nothing.
//
// NOTE: a button beside the control goes in `action`, never beside the whole field in a flex row
// (biome-plugins/no-field-beside-button.grit). The field is a column, so a button beside it lines
// up with the column and drops to the message as soon as one shows. `action` shares a row with the
// control alone, aligned at the top so a message the control renders itself does not move it, and
// the field's own message spans both below.
//
// NOTE: a wrapping <label> forwards a click on the `?` to the control, so a field that takes `help`
// or `action` is laid out with the title as a <label htmlFor> and both outside it. What picks that
// layout is the prop being PASSED, not its value: with `action={dirty && <Button/>}` the first
// keystroke would otherwise swap the wrapping label for the other layout, remounting the control
// under the person typing.
export function FormField(props: FormFieldProps) {
  const {
    label,
    children,
    helperText,
    error,
    required,
    className,
    group,
    help,
    helpLabel,
    action,
  } = props;
  const takesAction = "action" in props;
  const titleApart = takesAction || "help" in props;
  const labelId = useId();
  const generatedControlId = useId();
  // NOTE: the id of a plain wrapper (`<div id="x">`) is the wrapper's, not the control's.
  const ownControlId =
    isValidElement(children) &&
    (typeof children.type !== "string" || NATIVE_CONTROLS.has(children.type))
      ? (children.props as { id?: string }).id
      : undefined;
  const controlId = ownControlId ?? generatedControlId;
  const messageId = useId();
  const showError = !!error;
  const hasMessage = showError || !!helperText;

  const field = useMemo<FormFieldContextValue>(
    () => ({
      // NOTE: in `group` mode the wrapper carries aria-labelledby/aria-describedby
      // itself (there is no single control to point at), so neither id is handed
      // down. A control inside would otherwise take the group's title as its own
      // name and announce the same message twice.
      labelledById: group ? undefined : labelId,
      controlId: titleApart && !group ? controlId : undefined,
      describedById: hasMessage && !group ? messageId : undefined,
      required,
      invalid: showError,
    }),
    [
      controlId,
      group,
      hasMessage,
      labelId,
      messageId,
      required,
      showError,
      titleApart,
    ],
  );

  const title = (
    <span id={labelId} className="text-text-secondary text-sm font-medium">
      {label}
      {required && (
        <span aria-hidden="true" className="text-error ml-0.5">
          {REQUIRED_MARK}
        </span>
      )}
    </span>
  );

  const message = hasMessage ? (
    <span
      id={messageId}
      className={cn("text-xs", {
        "text-error": showError,
        "text-text-muted": !showError,
      })}
    >
      {showError ? error : helperText}
    </span>
  ) : null;

  const helpTrigger = help ? (
    <HelpPopover
      content={help}
      label={helpLabel ?? (typeof label === "string" ? label : undefined)}
    />
  ) : null;

  const besideAction = (control: ReactNode) =>
    takesAction ? (
      <div className="flex items-start gap-2">
        <div className="flex min-w-0 flex-1 flex-col gap-1.5">{control}</div>
        {action}
      </div>
    ) : (
      control
    );

  if (group) {
    return (
      <FormFieldContext.Provider value={field}>
        {/* biome-ignore lint/a11y/useSemanticElements: <fieldset>/<legend> carries UA border and legend-layout baggage this lightweight stacked field does not want; role="group" + aria-labelledby gives the same semantics. */}
        <div
          role="group"
          aria-labelledby={labelId}
          aria-describedby={hasMessage ? messageId : undefined}
          className={cn("flex flex-col gap-1.5", className)}
        >
          {helpTrigger ? (
            <div className="flex items-center gap-1.5">
              {title}
              {helpTrigger}
            </div>
          ) : (
            title
          )}
          {besideAction(children)}
          {message}
        </div>
      </FormFieldContext.Provider>
    );
  }

  if (titleApart) {
    return (
      <FormFieldContext.Provider value={field}>
        <div className={cn("flex flex-col gap-1.5", className)}>
          <div className="flex items-center gap-1.5">
            <label htmlFor={controlId} className="flex">
              {title}
            </label>
            {helpTrigger}
          </div>
          {besideAction(wireNativeControl(children, field))}
          {message}
        </div>
      </FormFieldContext.Provider>
    );
  }

  return (
    <FormFieldContext.Provider value={field}>
      <div className={cn("flex flex-col gap-1.5", className)}>
        {/* biome-ignore lint/a11y/noLabelWithoutControl: the control arrives as children (a real input/select/textarea); the rule cannot see through composition. */}
        <label className="flex flex-col gap-1.5">
          {title}
          {wireNativeControl(children, field)}
        </label>
        {message}
      </div>
    </FormFieldContext.Provider>
  );
}
