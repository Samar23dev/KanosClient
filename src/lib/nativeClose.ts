interface CloseRequest { preventDefault: () => void; }
interface CloseGuard {
  isLeaving: () => boolean;
  setLeaving: (value: boolean) => void;
  canLeave: () => Promise<boolean>;
  flush: () => Promise<void>;
  destroy: () => Promise<void>;
  onError: (error: unknown) => void;
  onBlocked: () => void;
}

export function createNativeCloseHandler(guard: CloseGuard) {
  return async (event: CloseRequest) => {
    // onCloseRequested otherwise destroys the window automatically after the handler resolves.
    event.preventDefault();
    if (guard.isLeaving()) return;
    guard.setLeaving(true);
    try {
      if (!await guard.canLeave()) { guard.onBlocked(); return; }
      await guard.flush();
      await guard.destroy();
    } catch (error) {
      guard.onError(error);
    } finally {
      guard.setLeaving(false);
    }
  };
}
