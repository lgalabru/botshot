// The wire types the harness uses, all imported from the web app's single definition
// (apps/web/src/lib/api/types.ts), which mirrors docs/api.md and docs/platform.md. Nothing is
// declared here: a change to the contract is a change there.

export type {
	AdminAction,
	Catalog,
	CreateMatchRequest,
	CrowdJoinResponse,
	Doc,
	DocEvent,
	DocMessage,
	EntryRequest,
	FeedMessage,
	GameInfo,
	GatewayModel,
	JoinResponse,
	Json,
	LiveEvent,
	MatchAdminView,
	MatchView,
	MediaInfo,
	Me,
	ModuleEntry,
	ModuleEntryRequest,
	ModuleStageResult,
	Phase,
	ReplayHeader,
	SettingValue,
	Settings,
	StageResult,
	Standing,
	Status
} from '../../web/src/lib/api/types.ts';
