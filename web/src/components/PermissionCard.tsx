import React, { useEffect, useState } from 'react';
import { PermissionRequest } from '../types';
import { usePresentValue } from '../hooks/usePresence';
import { ShieldIcon, SparkIcon } from './Icons';

export type RespondPermission = (
  rpcId: number | string,
  optionId: string,
  cancelled?: boolean,
  answers?: Record<string, string>
) => void;

interface PermissionCardProps {
  permission: PermissionRequest | null;
  onRespond: RespondPermission;
}

/** Tool approval, or the agent's multiple-choice questions (Claude AskUserQuestion). */
export const PermissionCard: React.FC<PermissionCardProps> = ({ permission, onRespond }) => {
  const presence = usePresentValue(permission);
  const perm = presence.value;
  // question text -> selected labels
  const [picked, setPicked] = useState<Record<string, string[]>>({});

  useEffect(() => {
    setPicked({});
  }, [permission?.rpcId]);

  if (!presence.mounted || !perm) return null;
  const questions = perm.kind === 'question' && perm.questions?.length ? perm.questions : null;

  const toggle = (q: string, label: string, multi?: boolean) =>
    setPicked((prev) => {
      const cur = prev[q] || [];
      const next = multi ? (cur.includes(label) ? cur.filter((l) => l !== label) : [...cur, label]) : [label];
      return { ...prev, [q]: next };
    });
  const allAnswered = questions ? questions.every((q) => (picked[q.question] || []).length > 0) : true;

  return (
    <section
      className={`permission-card ${questions ? 'is-question' : ''}`}
      role="dialog"
      aria-label={questions ? 'Question from the agent' : 'Tool approval required'}
      data-presence={presence.state}
    >
      <div className="permission-head">
        <span className="permission-icon" aria-hidden="true">
          {questions ? <SparkIcon size={18} /> : <ShieldIcon size={18} />}
        </span>
        <span>{questions ? 'Question' : 'Approval required'}</span>
      </div>

      {questions ? (
        <div className="question-list">
          {questions.map((q) => (
            <fieldset key={q.question} className="question-item">
              <legend className="permission-title">
                {q.header && <span className="question-header">{q.header}</span>}
                {q.question}
              </legend>
              <div className="question-options" role={q.multiSelect ? 'group' : 'radiogroup'}>
                {q.options.map((o) => {
                  const on = (picked[q.question] || []).includes(o.label);
                  return (
                    <button
                      key={o.label}
                      type="button"
                      role={q.multiSelect ? 'checkbox' : 'radio'}
                      aria-checked={on}
                      className={`question-option ${on ? 'is-on' : ''}`}
                      onClick={() => toggle(q.question, o.label, q.multiSelect)}
                    >
                      <span className="question-option-label">{o.label}</span>
                      {o.description && <span className="question-option-desc">{o.description}</span>}
                    </button>
                  );
                })}
              </div>
            </fieldset>
          ))}
        </div>
      ) : (
        <>
          <p className="permission-title">{perm.toolCall?.title || 'Run tool action'}</p>
          {perm.toolCall?.rawInput != null && (
            <pre className="tool-pre">
              {typeof perm.toolCall.rawInput === 'string'
                ? perm.toolCall.rawInput
                : JSON.stringify(perm.toolCall.rawInput, null, 2)}
            </pre>
          )}
        </>
      )}

      <div className="permission-actions">
        {questions ? (
          <>
            <button
              type="button"
              className="btn-primary btn-sm"
              disabled={!allAnswered}
              title={allAnswered ? 'Send your answers' : 'Pick an answer for every question'}
              onClick={() =>
                onRespond(
                  perm.rpcId,
                  'answer',
                  false,
                  Object.fromEntries(questions.map((q) => [q.question, (picked[q.question] || []).join(', ')]))
                )
              }
            >
              Send answers
            </button>
            <button type="button" className="btn-ghost btn-sm" onClick={() => onRespond(perm.rpcId, 'reject_once', true)}>
              Skip
            </button>
          </>
        ) : perm.options.length > 0 ? (
          perm.options.map((opt) => {
            const isReject = opt.kind?.startsWith('reject');
            const isAllowOnce = opt.kind === 'allow_once';
            return (
              <button
                key={opt.optionId}
                type="button"
                className={isReject ? 'btn-danger btn-sm' : isAllowOnce ? 'btn-primary btn-sm' : 'btn-secondary btn-sm'}
                onClick={() => onRespond(perm.rpcId, opt.optionId, false)}
              >
                {opt.name}
              </button>
            );
          })
        ) : (
          <>
            <button type="button" className="btn-primary btn-sm" onClick={() => onRespond(perm.rpcId, 'allow_once', false)}>
              Approve
            </button>
            <button type="button" className="btn-danger btn-sm" onClick={() => onRespond(perm.rpcId, 'reject_once', true)}>
              Disapprove
            </button>
          </>
        )}
      </div>
    </section>
  );
};
