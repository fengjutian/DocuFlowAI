import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { CircleCheck, CircleX, KeyRound, RefreshCw, ShieldAlert } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { EmptyState, ErrorNotice } from "@/components/common/EmptyState";
import { api } from "@/lib/api";
import { previewPayload, summarizePayload } from "@/lib/format";
import { useApiData } from "@/hooks/useApiData";

/** One request waiting for an answer, as the inbox shows it. */
interface InboxApproval {
  requestId: string;
  executionId: string;
  runtimeId?: string;
  tool?: string;
  payload: Record<string, unknown>;
}

/**
 * The approval inbox.
 *
 * A permission request belongs to a running execution, and the runtime that raised it waits for
 * the answer. Until now the only place to answer one was that execution's detail page — so a
 * request that arrived while the reader was looking elsewhere had nowhere to show up.
 *
 * The list comes from the server, which is the only one that knows which requests are still
 * waiting. The console does not rebuild it from the event stream: a client-side reconstruction of
 * "what is waiting" is not "what is waiting".
 */
export function ApprovalsPage() {
  const navigate = useNavigate();
  const [busy, setBusy] = useState<string | undefined>(undefined);
  // The request that is being denied, and the reason being written for it.
  const [denying, setDenying] = useState<InboxApproval | undefined>(undefined);
  const [reason, setReason] = useState("");
  const approvals = useApiData(() => api.listPendingApprovals(), [], { pollMs: 5000 });

  const pending = approvals.data?.approvals ?? [];
  const warnings = approvals.data?.warnings ?? [];

  const decide = async (
    approval: InboxApproval,
    decision: "approve" | "deny",
    why?: string
  ) => {
    setBusy(approval.requestId);
    try {
      await api.decideApproval(
        approval.executionId,
        approval.requestId,
        decision,
        why && why.trim() !== "" ? why.trim() : undefined
      );
      approvals.refresh();
      toast.success(decision === "approve" ? "已批准" : "已拒绝");
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(undefined);
    }
  };

  return (
    <div className="space-y-4">
      <Card className="border-border/70 bg-card/60">
        <CardHeader className="flex-row items-start justify-between space-y-0">
          <div>
            <CardTitle className="flex items-center gap-2 text-base">
              <KeyRound className="size-4 text-muted-foreground" />
              审批中心
            </CardTitle>
            <CardDescription>
              运行时提问、CodeWeaver 决定：未决请求不会被自动放行。这里列出**当前服务进程还活着的执行**的待办，
              服务重启后旧会话已不在，待办也就无法再批准。
            </CardDescription>
          </div>
          <Button size="sm" variant="outline" onClick={() => approvals.refresh()}>
            <RefreshCw className="size-4" />
            刷新
          </Button>
        </CardHeader>
        <CardContent className="space-y-4">
          {approvals.error ? <ErrorNotice error={approvals.error} onRetry={approvals.refresh} /> : null}

          {warnings.length > 0 ? (
            <div className="rounded-lg border border-amber-500/30 bg-amber-500/5 p-3">
              <p className="flex items-center gap-2 text-xs font-medium text-amber-700 dark:text-amber-300">
                <ShieldAlert className="size-4" />
                有运行时读不到自己的待办，下面这些待办可能没有列全
              </p>
              <ul className="mt-1 space-y-1 text-[11px] text-muted-foreground">
                {warnings.map(warning => (
                  <li key={warning} className="font-mono">{warning}</li>
                ))}
              </ul>
            </div>
          ) : null}

          {pending.length === 0 ? (
            <EmptyState
              icon={KeyRound}
              title="没有待审批的请求"
              description="有运行时要问的时候，这里会出现一条，可以在批准或拒绝之前看清它要做什么。"
            />
          ) : (
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>请求</TableHead>
                  <TableHead>执行</TableHead>
                  <TableHead>运行时</TableHead>
                  <TableHead>操作</TableHead>
                  <TableHead className="text-right">决定</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {pending.map(approval => (
                  <TableRow key={approval.requestId}>
                    <TableCell className="max-w-md space-y-2">
                      <p className="font-mono text-xs">{approval.requestId}</p>
                      <p className="text-xs text-muted-foreground">
                        {(approval.tool ?? summarizePayload(approval.payload)) || "未说明操作"}
                      </p>
                      <pre className="max-h-32 overflow-auto rounded-md border border-border/60 bg-background/70 p-2 text-[11px] whitespace-pre-wrap text-muted-foreground">
                        {previewPayload(approval.payload, 1200)}
                      </pre>
                    </TableCell>
                    <TableCell>
                      <button
                        type="button"
                        className="font-mono text-xs text-muted-foreground underline-offset-2 hover:underline"
                        onClick={() => navigate(`/executions/${approval.executionId}`)}
                      >
                        {approval.executionId}
                      </button>
                    </TableCell>
                    <TableCell className="text-xs">
                      {approval.runtimeId ?? (
                        <span className="text-muted-foreground">未知运行时</span>
                      )}
                    </TableCell>
                    <TableCell className="text-xs text-muted-foreground">
                      {approval.tool ?? "—"}
                    </TableCell>
                    <TableCell className="space-x-2 text-right">
                      <Button
                        size="sm"
                        disabled={busy !== undefined}
                        onClick={() => void decide(approval, "approve")}
                      >
                        <CircleCheck className="size-4" />
                        批准
                      </Button>
                      <Button
                        size="sm"
                        variant="outline"
                        disabled={busy !== undefined}
                        onClick={() => {
                          setDenying(approval);
                          setReason("");
                        }}
                      >
                        <CircleX className="size-4" />
                        拒绝
                      </Button>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </CardContent>
      </Card>

      {/*
        A denial without a reason is an answer nobody can learn from later: the audit trail keeps
        the decision, and the reason is what makes it useful.
      */}
      <Dialog open={denying !== undefined} onOpenChange={open => !open && setDenying(undefined)}>
        <DialogContent className="sm:max-w-lg">
          <DialogHeader>
            <DialogTitle>拒绝这个请求</DialogTitle>
            <DialogDescription>
              {denying ? `${denying.requestId} · 执行 ${denying.executionId}` : ""}
              。拒绝的理由会写进审计记录，可以留空。
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-2">
            <Label htmlFor="deny-reason">理由</Label>
            <Textarea
              id="deny-reason"
              value={reason}
              rows={3}
              placeholder="例：这个工作区不允许执行 shell 命令"
              onChange={event => setReason(event.target.value)}
            />
          </div>
          <DialogFooter>
            <Button variant="outline" onClick={() => setDenying(undefined)}>
              取消
            </Button>
            <Button
              variant="destructive"
              disabled={denying === undefined || busy !== undefined}
              onClick={() => {
                if (!denying) return;
                void decide(denying, "deny", reason).then(() => setDenying(undefined));
              }}
            >
              确认拒绝
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
