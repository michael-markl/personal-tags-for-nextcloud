<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Dav;

use OCA\DAV\Connector\Sabre\Directory;
use OCA\DAV\Connector\Sabre\Node;
use OCA\PersonalTags\Db\TagStore;
use OCP\IUserSession;
use Sabre\DAV\ICollection;
use Sabre\DAV\INode;
use Sabre\DAV\PropFind;
use Sabre\DAV\Server;
use Sabre\DAV\ServerPlugin;

/**
 * Adds the read-only property `pt:personal-tags`, the current user's tags of a file as a JSON array.
 *
 * Folder listings load the tags of all children with one query.
 */
class PersonalTagsPlugin extends ServerPlugin {
	public const NS = 'https://github.com/michael-markl/personal-tags/ns';
	public const TAGS_PROPERTY = '{' . self::NS . '}personal-tags';

	/** @var array<int, list<string>> */
	private array $cache = [];
	/** @var array<string, true> */
	private array $preloadedDirectories = [];

	public function __construct(
		private TagStore $store,
		private IUserSession $userSession,
	) {
	}

	#[\Override]
	public function initialize(Server $server): void {
		$server->xml->namespaceMap[self::NS] = 'pt';
		$server->on('preloadCollection', $this->preloadCollection(...));
		$server->on('preloadProperties', $this->preloadProperties(...));
		$server->on('propFind', $this->propFind(...));
	}

	private function preloadCollection(PropFind $propFind, ICollection $collection): void {
		if (!$collection instanceof Directory || $propFind->getStatus(self::TAGS_PROPERTY) === null
			|| isset($this->preloadedDirectories[$collection->getPath()])) {
			return;
		}
		$fileIds = [(int)$collection->getId()];
		foreach ($collection->getChildren() as $child) {
			if ($child instanceof Node) {
				$fileIds[] = (int)$child->getId();
			}
		}
		$this->prefetch($fileIds);
		$this->preloadedDirectories[$collection->getPath()] = true;
	}

	/**
	 * @param list<INode> $nodes
	 * @param list<string> $requestProperties
	 */
	private function preloadProperties(array $nodes, array $requestProperties): void {
		if (!in_array(self::TAGS_PROPERTY, $requestProperties, true)) {
			return;
		}
		$fileIds = [];
		foreach ($nodes as $node) {
			if ($node instanceof Node) {
				$fileIds[] = (int)$node->getId();
			}
		}
		$this->prefetch($fileIds);
	}

	private function propFind(PropFind $propFind, INode $node): void {
		if (!$node instanceof Node) {
			return;
		}
		$propFind->handle(self::TAGS_PROPERTY, function () use ($node): ?string {
			$userId = $this->userSession->getUser()?->getUID();
			if ($userId === null) {
				return null;
			}
			$fileId = (int)$node->getId();
			if (!array_key_exists($fileId, $this->cache)) {
				$this->cache[$fileId] = $this->store->getTags($userId, $fileId);
			}
			return json_encode($this->cache[$fileId], JSON_THROW_ON_ERROR | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
		});
	}

	/** @param list<int> $fileIds */
	private function prefetch(array $fileIds): void {
		$userId = $this->userSession->getUser()?->getUID();
		if ($userId === null || $fileIds === []) {
			return;
		}
		$tags = $this->store->getTagsForFiles($userId, $fileIds);
		foreach ($fileIds as $fileId) {
			$this->cache[$fileId] = $tags[$fileId] ?? [];
		}
	}
}
