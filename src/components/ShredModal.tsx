import { Button, Modal } from 'react-bootstrap';

interface ShredModalProps {
  /** Program name shown in the warning copy. */
  name: string;
  /** Performs the delete. */
  onConfirm: () => void;
  onClose: () => void;
}

/** A confirmation popup for the destructive Shred action. */
export function ShredModal({ name, onConfirm, onClose }: ShredModalProps) {
  const shred = () => {
    onConfirm();
    onClose();
  };

  return (
    <Modal show onHide={onClose} centered>
      <Modal.Header closeButton>
        <Modal.Title>Shred program</Modal.Title>
      </Modal.Header>
      <Modal.Body>
        Shred &ldquo;{name}&rdquo;? This cannot be undone.
      </Modal.Body>
      <Modal.Footer>
        <Button className="btn-bureau" onClick={onClose}>
          Cancel
        </Button>
        <Button className="btn-bureau danger" onClick={shred}>
          Shred
        </Button>
      </Modal.Footer>
    </Modal>
  );
}
