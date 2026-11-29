import { useState, type FormEvent } from 'react';
import { Button, Form, Modal } from 'react-bootstrap';
import { useApp, useDispatch } from '../state/store';

/** Popup that appears when brief/brief-str needs input and the tray is empty. */
export function BriefInputModal() {
  const { machine } = useApp();
  const dispatch = useDispatch();
  const [text, setText] = useState('');

  if (!machine?.waitingForInput) return null;

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    // The web prompt submits a line at a time, like Enter in a terminal. Keep
    // that line terminator in the input stream for programs that read stdin.
    const submitted = text.length === 0 || text.endsWith('\n') ? text : `${text}\n`;
    dispatch({ type: 'submit-brief-input', text: submitted });
    setText('');
  }

  function cancel() {
    dispatch({ type: 'cancel-brief-input' });
    setText('');
  }

  return (
    <Modal show onHide={cancel} centered>
      <Modal.Header closeButton>
        <Modal.Title>Input</Modal.Title>
      </Modal.Header>
      <Form onSubmit={submit}>
        <Modal.Body>
          <Form.Control
            type="text"
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder="Type input for the program…"
            autoFocus
          />
        </Modal.Body>
        <Modal.Footer>
          <Button className="btn-bureau" type="button" onClick={cancel}>
            Cancel
          </Button>
          <Button className="btn-bureau primary" type="submit">
            Submit
          </Button>
        </Modal.Footer>
      </Form>
    </Modal>
  );
}
