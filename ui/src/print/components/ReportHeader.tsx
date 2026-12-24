import { ko } from "../../i18n/ko";
import type { PrintDoc } from "../buildPrintDoc";

const D = ko.print.doc;

export function ReportHeader({ doc }: { doc: PrintDoc }) {
  const meta: Array<[string, string]> = [
    [D.metaTargets, doc.meta.targets],
    [D.metaWindow, doc.meta.window],
    [D.metaLoad, doc.meta.load],
    [D.metaIdent, doc.meta.ident],
  ];
  return (
    <header className="p-head">
      <div className="p-head-top">
        <div className="p-head-titles">
          <div className="p-kicker">{D.kicker}</div>
          <h1 className="p-h1">{doc.title}</h1>
        </div>
        <div className="p-head-right">
          <div>{D.docNo}</div>
          <div>{D.created(doc.createdDate)}</div>
        </div>
      </div>
      <div className="p-meta">
        {meta.map(([label, value]) => (
          <div key={label}>
            <span>{label}</span>
            {value}
          </div>
        ))}
      </div>
      <div className="p-meta-basis">
        <div>
          <span>{D.metaLatencyBasis}</span>
          <div className="p-meta-basis-value">{doc.meta.latencyBasis}</div>
        </div>
        <div>
          <span>{ko.connectionMode.title}</span>
          <div className="p-meta-basis-value">{doc.meta.connection}</div>
        </div>
        {doc.meta.basis && (
          <div>
            <span>{D.metaBasis}</span>
            <div className="p-meta-basis-value">{doc.meta.basis}</div>
          </div>
        )}
        {doc.meta.basis && doc.meta.basisOther && (
          <div>
            <span>{D.metaBasisOther}</span>
            <div className="p-meta-basis-value">{doc.meta.basisOther}</div>
          </div>
        )}
      </div>
      {doc.meta.sampleNote && (
        <div className="p-meta-sample">
          <div>{doc.meta.sampleNote}</div>
        </div>
      )}
      {doc.meta.setupNote && (
        <div className="p-meta-basis">
          <div>{doc.meta.setupNote}</div>
        </div>
      )}
    </header>
  );
}
