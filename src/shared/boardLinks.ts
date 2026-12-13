import { pipelineLabel, type PullRequest, type WorkItem } from './devops'
import { workTypeLabel } from './workBoard'

type Relation = { rel?: string; url?: string }
const PR_ARTIFACT = /^vstfs:\/\/\/Git\/PullRequestId\/(?:[^/%]+(?:%2F|\/)){2}(\d+)$/i
const CLOSING = /(?<![\w/#])(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?)\s*:?\s+#(\d+)\b/gi

/** The pull request ids an Azure work item points at through its artifact links, without repeats. */
export function pullRequestIdsFromRelations(relations: readonly Relation[] | undefined): number[] {
  const ids = (relations ?? []).flatMap(relation => {
    const match = relation.rel === 'ArtifactLink' ? PR_ARTIFACT.exec(relation.url ?? '') : null
    return match ? [Number(match[1])] : []
  })
  return [...new Set(ids)]
}

/** The issue numbers a pull request description closes with "Closes #12", "Fixes #12" or "Resolves #12". */
export function closingIssueNumbers(body: string): number[] {
  return [...new Set([...body.matchAll(CLOSING)].map(match => Number(match[1])))]
}

/** Gives the item the pull requests that name it, next to the ones the service already listed. */
export function mergePullRequestLinks(item: WorkItem, prs: readonly PullRequest[]): WorkItem {
  const known = new Set((item.pullRequests ?? []).map(link => link.id))
  const added = prs.filter(pr => !known.has(pr.id) && pr.workItems?.some(link => link.id === item.id)).map(pr => ({ id: pr.id }))
  return added.length ? { ...item, pullRequests: [...(item.pullRequests ?? []), ...added] } : item
}

/** "User Story #19" once the item is known, else "#19". */
export function linkedItemLabel(link: { id: number }, item: WorkItem | undefined): string {
  return item?.type ? `${workTypeLabel(item.type)} #${link.id}` : `#${link.id}`
}

/** "PR #42 Failed", or "PR #42" while the pull request is not in the list. */
export function linkedPullRequestText(link: { id: number }, pr: PullRequest | undefined): string {
  return pr ? `PR #${link.id} ${pipelineLabel[pr.pipeline]}` : `PR #${link.id}`
}
