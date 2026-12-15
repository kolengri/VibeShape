"""Selector solids must act on the captured source lattice, including sub-cell tools."""

import numpy as np
import pytest
import trimesh

from obstacle_fixtures import obstacle_bar
from test_solver import solver


def captured(mesh):
    return {"vertices": mesh.vertices.ravel().tolist(), "indices": mesh.faces.ravel().tolist()}


def test_diagonal_clearance_follows_the_body_instead_of_its_bounding_box():
    tool = trimesh.creation.box(extents=[3.6, 0.1, 1.6])
    tool.apply_transform(trimesh.transformations.rotation_matrix(np.pi / 4, [0, 0, 1]))
    tool.apply_translation([0, 0, 1])
    request = dict(obstacle_bar(), obstacleBodies=[captured(tool)], includeVoxelGrid=True)
    result = solver.solve(request)
    cells = set(map(tuple, result["voxelGrid"]["cells"]))
    assert (3, 0, 2) not in cells and (6, 3, 3) not in cells
    assert (3, 3, 2) in cells and (6, 0, 3) in cells
    assert result["baseline"]["volumeMm3"] == len(cells)


def test_tiny_preserved_body_and_closed_contact_survive_removal():
    tool = trimesh.creation.box(extents=[0.1, 0.1, 0.1])
    tool.apply_translation([0.05, 1.8, 1.8])
    request = dict(obstacle_bar(5), preserveBodies=[captured(tool)], includeVoxelGrid=True)
    result = solver.solve(request)
    assert result["status"] == "improved"
    assert {(4, 3, 3), (5, 3, 3)} <= set(map(tuple, result["voxelGrid"]["cells"]))
    with pytest.raises(solver.SolverError, match="intersect protected"):
        solver.solve(dict(request, obstacleBodies=[captured(tool)]))


def test_unused_or_conflicting_selectors_cannot_silently_disappear():
    sphere = trimesh.creation.icosphere(subdivisions=1, radius=0.25)
    sphere.apply_translation([-4.5, 0, 0])
    with pytest.raises(solver.SolverError, match="intersect protected"):
        solver.solve(dict(obstacle_bar(), obstacleBodies=[captured(sphere)]))
    sphere.apply_translation([30, 0, 0])
    for key in ("obstacleBodies", "preserveBodies"):
        with pytest.raises(solver.SolverError, match="misses all source cells"):
            solver.solve({**obstacle_bar(), key: [captured(sphere)]})


def test_acute_selector_tip_crossing_a_cell_face_is_not_discarded_by_area():
    tool = trimesh.Trimesh(
        vertices=[[1.00001, 0.5, 0.5], [0.2, 0.49999, 0.49999],
                  [0.2, 0.50001, 0.49999], [0.2, 0.5, 0.50001]],
        faces=[[1, 3, 2], [0, 1, 2], [0, 2, 3], [0, 3, 1]],
        process=False,
    )
    cells = np.array([[0, 0, 0], [1, 0, 0], [2, 0, 0]])
    for key in ("obstacleBodies", "preserveBodies"):
        mask = solver._body_mask({key: [captured(tool)]}, key, cells, np.zeros(3), 1, None)
        assert mask.tolist() == [True, True, False]
