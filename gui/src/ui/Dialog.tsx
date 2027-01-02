import { useEffect, useRef, type ReactNode } from "react";

interface Props {
  title: string;
  onClose: () => void;
  children: ReactNode;
  /** The buttons, in the order they are read: the one that goes on last. */
  actions?: ReactNode;
  wide?: boolean;
  /** The id of what the dialog says, where a screen reader is to read it with the title. */
  describedBy?: string;
}

/**
 * A question or something to read, over the page. The system's own dialog:
 * what is under it cannot be reached while it is open, Escape closes it,
 * and when it closes the keyboard is back where it was.
 */
export function Dialog({ title, onClose, children, actions, wide, describedBy }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current;
    // Where the keyboard was when the question was asked: it goes back there when it is answered.
    const from = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    if (dialog && !dialog.open) dialog.showModal?.();
    return () => {
      dialog?.close?.();
      if (from?.isConnected) from.focus();
    };
  }, []);
  return (
    <dialog
      ref={ref}
      className={wide ? "dialog wide" : "dialog"}
      aria-labelledby="dialog-title"
      aria-describedby={describedBy}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      onClick={(event) => {
        // A click on what is behind the dialog closes it, as Escape does.
        if (event.target === ref.current) onClose();
      }}
    >
      <div className="dialog-body">
        <h2 id="dialog-title">{title}</h2>
        {children}
        {actions ? <div className="dialog-actions">{actions}</div> : null}
      </div>
    </dialog>
  );
}
