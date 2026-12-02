import { useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { RefreshCw, Search, ShieldCheck } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Badge } from "@/components/ui/badge";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { EmptyState, ErrorNotice } from "@/components/common/EmptyState";
import { api } from "@/lib/api";
import { relativeTime } from "@/lib/format";
import { useApiData } from "@/hooks/useApiData";

/**
 * The policy snapshots.
 *
 * A policy snapshot says what one execution was allowed to do: the capabilities it was granted,
 * the ones it was refused, the paths it may write and when the grant expires. Those records are
 * written before every run, but until now there was no way to read them all — the trace only
 * answers for one execution at a time.
 *
 * The list comes from the server, which owns the records. The console does not rebuild them from
 * the event stream: a permission that was granted is a fact, not an inference.
 */
export function PolicyPage() {
  const navigate = useNavigate();
  const [filter, setFilter] = useState("");
  const snapshots = useApiData(() => api.listPolicySnapshots(), []);

  const all = snapshots.data?.policySnapshots ?? [];
  const filtered = useMemo(() => {
    const keyword = filter.trim().toLowerCase();
    if (keyword === "") return all;
    return all.filter(
      item =>
        item.id.toLowerCase().includes(keyword) ||
        item.executionId.toLowerCase().includes(keyword) ||
        item.taskId.toLowerCase().includes(keyword) ||
        item.projectId.toLowerCase().includes(keyword)
    );
  }, [all, filter]);

  return (
    <div className="space-y-4">
      <Card className="border-border/70 bg-card/60">
        <CardHeader className="flex-row items-start justify-between space-y-0">
          <div>
            <CardTitle className="flex items-center gap-2 text-base">
              <ShieldCheck className="size-4 text-muted-foreground" />
              策略快照
            </CardTitle>
            <CardDescription>
              每条记录是一次执行被授予的权限：授了什么、拒了什么、允许写哪些路径、什么时候过期。
              快照在执行开始前就写好，这里读的是服务端存下来的那一份。
            </CardDescription>
          </div>
          <Button size="sm" variant="outline" onClick={() => snapshots.refresh()}>
            <RefreshCw className="size-4" />
            刷新
          </Button>
        </CardHeader>
        <CardContent className="space-y-4">
          {snapshots.error ? (
            <ErrorNotice error={snapshots.error} onRetry={snapshots.refresh} />
          ) : null}

          <div className="relative">
            <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
            <Input
              value={filter}
              placeholder="按快照、执行、任务或项目过滤"
              className="pl-9"
              onChange={event => setFilter(event.target.value)}
            />
          </div>

          {filtered.length === 0 ? (
            <EmptyState
              icon={ShieldCheck}
              title={all.length === 0 ? "还没有策略快照" : "没有匹配的快照"}
              description={
                all.length === 0
                  ? "启动一次执行后，这里会列出它被授予的权限与有效期。"
                  : "换个关键字再找。"
              }
            />
          ) : (
            <ScrollArea className="max-h-[520px]">
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>快照</TableHead>
                    <TableHead>执行</TableHead>
                    <TableHead>版本</TableHead>
                    <TableHead>授予</TableHead>
                    <TableHead>拒绝</TableHead>
                    <TableHead>允许路径</TableHead>
                    <TableHead>过期</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {filtered.map(snapshot => (
                    <TableRow key={snapshot.id}>
                      <TableCell className="space-y-1">
                        <p className="font-mono text-xs">{snapshot.id}</p>
                        <p className="text-[11px] text-muted-foreground">
                          {snapshot.taskId} · {relativeTime(snapshot.createdAt)}
                        </p>
                      </TableCell>
                      <TableCell>
                        <button
                          type="button"
                          className="font-mono text-xs text-muted-foreground underline-offset-2 hover:underline"
                          onClick={() => navigate(`/executions/${snapshot.executionId}`)}
                        >
                          {snapshot.executionId}
                        </button>
                      </TableCell>
                      <TableCell className="text-xs">{snapshot.policyVersion}</TableCell>
                      <TableCell>
                        <div className="flex flex-wrap gap-1">
                          {snapshot.grantedCapabilities.length === 0 ? (
                            <span className="text-xs text-muted-foreground">—</span>
                          ) : (
                            snapshot.grantedCapabilities.map(capability => (
                              <Badge key={capability} variant="outline" className="text-[10px]">
                                {capability}
                              </Badge>
                            ))
                          )}
                        </div>
                      </TableCell>
                      <TableCell>
                        <div className="flex flex-wrap gap-1">
                          {snapshot.deniedCapabilities.length === 0 ? (
                            <span className="text-xs text-muted-foreground">—</span>
                          ) : (
                            snapshot.deniedCapabilities.map(capability => (
                              <Badge
                                key={capability}
                                variant="outline"
                                className="border-amber-500/40 text-[10px] text-amber-700 dark:text-amber-300"
                              >
                                {capability}
                              </Badge>
                            ))
                          )}
                        </div>
                      </TableCell>
                      <TableCell className="max-w-48 text-xs text-muted-foreground">
                        {snapshot.allowedPaths.length === 0 ? (
                          "—"
                        ) : (
                          <ul className="space-y-0.5">
                            {snapshot.allowedPaths.map(path => (
                              <li key={path} className="font-mono text-[11px] break-all">{path}</li>
                            ))}
                          </ul>
                        )}
                      </TableCell>
                      <TableCell className="text-xs text-muted-foreground">
                        {relativeTime(snapshot.expiresAt)}
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </ScrollArea>
          )}
        </CardContent>
      </Card>
    </div>
  );
}
