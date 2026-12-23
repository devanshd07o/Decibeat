import { useEffect, useRef, useState } from "react";
import type { AuthStatus } from "../types";

export function AccountAvatar({ account }: { account: AuthStatus }) {
  const label = account.displayName.trim() || account.email;
  const initials = label.split(/\s+/).slice(0, 2).map(word => Array.from(word)[0]).join("");
  return <span aria-hidden="true" className="account-avatar">{initials.toUpperCase()}</span>;
}

export function AccountDialog({ account, onClose, onSignOut }: {
  account: AuthStatus;
  onClose: () => void;
  onSignOut: () => Promise<void>;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState(false);
  useEffect(() => {
    const element = dialog.current!;
    element.showModal();
    return () => element.close();
  }, []);
  const signOut = async () => {
    setPending(true);
    setError(false);
    try {
      await onSignOut();
    } catch {
      setPending(false);
      setError(true);
    }
  };
  return (
    <dialog className="account-dialog" ref={dialog} aria-labelledby="account-title"
      onCancel={e => { e.preventDefault(); if (!pending) onClose(); }}>
      <h2 id="account-title">Google account</h2>
      <div className="account-person">
        <AccountAvatar account={account} />
        <div><strong>{account.displayName || "Google account"}</strong><bdi>{account.email}</bdi></div>
      </div>
      <p>Signing out locks Control on this PC. You can still dictate, take notes and use AI Action. Your saved API keys stay on this device.</p>
      {error && <p role="alert">Couldn’t sign out. Try again or quit Decibeat to end the session.</p>}
      <div className="account-actions">
        <button type="button" className="btn" disabled={pending} onClick={onClose}>Close</button>
        <button type="button" className="btn btn--danger" disabled={pending} onClick={signOut}>
          {pending ? "Signing out…" : "Sign out"}
        </button>
      </div>
    </dialog>
  );
}
