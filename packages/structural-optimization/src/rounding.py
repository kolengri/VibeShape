"""Inward voxel-edge rounding and FEM of the resulting faceted solid.

Loaded into the verified voxel solver's Python namespace by its worker.
"""

from skfem import ElementTetP1, MeshTet


_ROUND_CORNERS = np.asarray(list(itertools.product((0, 1), repeat=3)))
_ROUND_CORNER_IDS = {tuple(corner): i for i, corner in enumerate(_ROUND_CORNERS)}


def _round_grid_templates():
    tets = []
    for axes in itertools.permutations(range(3)):
        steps = np.eye(3, dtype=int)[list(axes)]
        corners = [(0, 0, 0), tuple(steps[0]), tuple(steps[0] + steps[1]), (1, 1, 1)]
        if np.linalg.det(steps) < 0:
            corners[1], corners[2] = corners[2], corners[1]
        tets.append([_ROUND_CORNER_IDS[corner] for corner in corners])
    faces = []
    for axis, side in itertools.product(range(3), range(2)):
        corner = np.zeros(3, dtype=int)
        corner[axis] = side
        u, v = np.eye(3, dtype=int)[[(axis + 1) % 3, (axis + 2) % 3]]
        corners = [corner, corner + u, corner + u + v, corner + v]
        if side == 0:
            corners[1], corners[3] = corners[3], corners[1]
        faces.append([_ROUND_CORNER_IDS[tuple(point)] for point in corners])
    return np.asarray(tets), np.asarray(faces)


_ROUND_TETS, _ROUND_FACES = _round_grid_templates()


def _round_radius(cells, origin, cell_size, fdm_context):
    radius = 0.24  # Fraction of a cell; the tangent bands on opposite ends cannot overlap.
    if fdm_context is None:
        return radius, 0.0
    settings = fdm_context["settings"]
    _require(settings["supportMode"] == "allowed", "rounding-unavailable",
             "Rounded surfaces require the Supports allowed policy.")
    bound = _fdm_feature_bound(cells, origin, cell_size, fdm_context)
    # Each filled proof cube keeps an inset cube. Reserve one float32 step
    # at each side for world-coordinate arithmetic and capture rounding.
    bounds = origin + np.vstack((cells.min(axis=0), cells.max(axis=0) + 1)) * cell_size
    coordinate_step = float(np.spacing(np.float32(np.abs(bounds).max())))
    margin = bound - settings["minFeatureSizeMm"] - 2 * coordinate_step
    radius = min(radius, margin / (4 * cell_size))
    _require(radius >= 0.01, "rounding-unavailable",
             "The verified cells have insufficient minimum-feature margin for rounding.")
    return radius, bound - 2 * (radius * cell_size + coordinate_step)


def _round_edge_knots(first, last, nodes, directions, moving, radius, coordinates):
    edge = nodes[last] - nodes[first]
    axis = int(np.flatnonzero(edge)[0])
    knots = []
    for endpoint, step in ((first, edge), (last, -edge)):
        if not moving[endpoint]:
            continue
        transverse = directions[endpoint].copy()
        transverse[axis] = 0
        # Sample the circular transition to a planar face and the constant
        # transverse inset where the edge itself meets two exterior faces.
        is_convex_edge = np.count_nonzero(transverse) == 2
        offsets = ((0.5, 1 - math.sqrt(0.75)), (1, 0))
        if is_convex_edge:
            inset = 1 - 1 / math.sqrt(2)
            offsets = ((0.5, inset), (1, inset))
        for distance, inset in offsets:
            knots.append(len(coordinates))
            coordinates.append(nodes[endpoint] + radius * (distance * step + inset * transverse))
    # Each endpoint contributes in order of increasing distance from itself.
    if moving[last]:
        knots[-2:] = reversed(knots[-2:])
    return tuple(knots)


def _round_grid(cells, protected, radius):
    nodes, inverse = np.unique((cells[:, None, :] + _ROUND_CORNERS).reshape(-1, 3),
                               axis=0, return_inverse=True)
    cell_nodes = inverse.reshape(-1, 8)
    # A node can move along an axis only if all its incident cells extend
    # to the same side. At least two such axes identify a convex edge or corner.
    low = np.zeros(nodes.shape, dtype=bool)
    high = np.zeros(nodes.shape, dtype=bool)
    np.logical_or.at(low, inverse, np.tile(_ROUND_CORNERS == 0, (len(cells), 1)))
    np.logical_or.at(high, inverse, np.tile(_ROUND_CORNERS == 1, (len(cells), 1)))
    directions = low.astype(int) - high
    exposed_axes = np.count_nonzero(directions, axis=1)
    moving = exposed_axes >= 2
    frozen_cells = np.array([tuple(cell) in protected for cell in cells])
    moving[cell_nodes[frozen_cells]] = False
    _require(np.any(moving), "rounding-unavailable", "There are no unprotected convex edges to round.")
    inset = radius * (1 - 1 / np.sqrt(exposed_axes[moving]))
    coordinates = nodes.astype(float)
    coordinates[moving] += directions[moving] * inset[:, None]
    coordinates = list(coordinates)

    modified = moving[cell_nodes].any(axis=1)
    ordinary = cell_nodes[~modified][:, _ROUND_TETS].reshape(-1, 4)
    refined = []
    edge_knots = {}
    face_centers = {}
    for cell, corners in zip(cells[modified], cell_nodes[modified]):
        center = len(coordinates)
        coordinates.append(cell + 0.5)
        for face in corners[_ROUND_FACES]:
            a, b, c, d = face
            if not np.any(moving[face]):
                refined.extend(((center, a, b, c), (center, a, c, d)))
                continue
            key = tuple(sorted(face))
            if key not in face_centers:
                face_centers[key] = len(coordinates)
                coordinates.append(nodes[face].mean(axis=0))
            hub = face_centers[key]
            ring = []
            for first, last in ((a, b), (b, c), (c, d), (d, a)):
                ring.append(first)
                edge = (min(first, last), max(first, last))
                if edge not in edge_knots:
                    edge_knots[edge] = _round_edge_knots(*edge, nodes, directions, moving, radius, coordinates)
                knots = edge_knots[edge]
                ring.extend(knots if first < last else reversed(knots))
            refined.extend((center, hub, first, last) for first, last in zip(ring, ring[1:] + ring[:1]))
    return nodes, moving, np.asarray(coordinates), np.vstack((ordinary, refined))


def _round_surface(mesh, facets, world, volume, deadline):
    triangles = mesh.facets[:, facets].T.copy()
    corners = mesh.p.T[triangles]
    owners = mesh.t[:, mesh.f2t[0, facets]].T
    outward = corners[:, 0] - mesh.p.T[owners].mean(axis=1)
    normals = np.cross(corners[:, 1] - corners[:, 0], corners[:, 2] - corners[:, 0])
    reverse = np.einsum("ij,ij->i", normals, outward) < 0
    triangles[reverse] = triangles[reverse, ::-1]
    used, inverse = np.unique(triangles, return_inverse=True)
    triangles = inverse.reshape(-1, 3)
    local = trimesh.Trimesh(mesh.p.T[used], triangles, process=False)
    _check_surface(local, "Rounded surface", deadline)
    _require(math.isclose(local.volume, volume, rel_tol=1e-8), "invalid-mesh",
             "Rounded surface volume does not match the analyzed tetrahedra.")
    return trimesh.Trimesh(world[used], triangles, process=False)


def _round_tet_volume(points, tets, error_message):
    volume = 0.0
    for start in range(0, len(tets), 65536):
        a, b, c, d = points[tets[start:start + 65536]].transpose(1, 0, 2)
        volumes = np.einsum("ij,ij->i", np.cross(b - a, c - a), d - a) / 6
        _require(np.all(volumes > 0), "invalid-mesh", error_message)
        volume += float(volumes.sum())
    return volume


def _round_elasticity(mesh, nodes, moving, facets, parameters, fixed_keys, loads):
    basis = Basis(mesh, ElementVector(ElementTetP1()), intorder=1)
    lam, mu = lame_parameters(parameters[0], parameters[1])
    stiffness = asm(linear_elasticity(lam, mu), basis).tocsr()
    node_lookup = {tuple(point): i for i, point in enumerate(nodes)}
    _require(fixed_keys <= node_lookup.keys(), "boundary-condition-lost", "Rounding loses a support node.")
    fixed_nodes = [node_lookup[key] for key in sorted(fixed_keys)]
    _require(not np.any(moving[fixed_nodes]), "boundary-condition-lost", "Rounding changes a support node.")
    fixed_dofs = basis.nodal_dofs[:, fixed_nodes].ravel()
    free = np.setdiff1d(np.arange(basis.N), fixed_dofs)
    facet_lookup = {tuple(mesh.facets[:, f]): f for f in facets}
    metrics = []
    for load in loads:
        trace = {"phase": "rounded-solid", "case": str(load["name"]).replace("\n", " ")[:40]}
        force = np.zeros(basis.N)
        for term in [load] + load.get("additionalLoads", []):
            load_facets = []
            for quad in term["facets"]:
                _require(quad <= node_lookup.keys(), "boundary-condition-lost", "Rounding loses a loaded exterior facet.")
                a, b, c, d = sorted(node_lookup[point] for point in quad)
                first, second = (a, b, d), (a, c, d)
                _require(not np.any(moving[[a, b, c, d]]) and first in facet_lookup and second in facet_lookup,
                         "boundary-condition-lost", "Rounding changes a loaded exterior facet.")
                load_facets.extend((facet_lookup[first], facet_lookup[second]))
            facet_basis = FacetBasis(mesh, basis.elem, facets=np.array(load_facets), intorder=2)
            traction = term["force"] / float(facet_basis.dx.sum())

            @LinearForm
            def distributed_load(v, _):
                return dot(traction[:, None, None], v)

            term_force = asm(distributed_load, facet_basis)
            _require(np.allclose(term_force[basis.nodal_dofs].sum(axis=1), term["force"], rtol=1e-9, atol=1e-9),
                     "numerical-failure", "Rounded-solid integrated load does not match its specified resultant.")
            force += term_force

        try:
            displacement = fem_solve(*condense(stiffness, force, D=fixed_dofs), solver=_solve_elasticity,
                                     solve_trace=trace)
        except (RuntimeError, ValueError) as error:
            if isinstance(error, SolverError):
                raise
            raise SolverError("numerical-failure", "The rounded-solid elasticity solve failed or is singular.") from error
        _require(np.isfinite(displacement).all(), "numerical-failure", "Rounded-solid elasticity returned non-finite displacement.")
        residual = (stiffness @ displacement - force)[free]
        trace.update(residual=float(np.linalg.norm(residual)),
                     limit=1e-8 * max(float(np.linalg.norm(force[free])), 1e-12))
        if not trace["residual"] <= trace["limit"]:
            raise _elasticity_diagnostic("The rounded-solid equilibrium residual exceeds its tolerance.", trace)
        # P1 tetrahedra have constant element strain and stress. Evaluate
        # each element without averaging over the shared nodes.
        strain = sym_grad(basis.interpolate(displacement))
        _require(float(np.sqrt(np.sum(strain ** 2, axis=(0, 1))).max()) <= 0.05,
                 "small-strain-limit", "The rounded solid exceeds the supported small-strain regime.")
        stress = linear_stress(lam, mu)(strain)
        mean = np.trace(stress, axis1=0, axis2=1) / 3
        deviator = stress - np.eye(3)[:, :, None, None] * mean
        max_stress = float(np.sqrt(1.5 * np.sum(deviator ** 2, axis=(0, 1))).max())
        max_displacement = float(np.linalg.norm(displacement[basis.nodal_dofs], axis=0).max())
        compliance = float(force @ displacement)
        _require(math.isfinite(max_stress) and math.isfinite(compliance) and math.isfinite(max_displacement)
                 and max_stress > 0 and compliance > 0,
                 "numerical-failure", "Rounded-solid elasticity produced invalid stress or energy.")
        metrics.append({"name": load["name"], "maxVonMisesMpa": max_stress,
                        "maxDisplacementMm": max_displacement, "safetyFactor": parameters[2] / max_stress,
                        "complianceNmm": compliance})
    return metrics


def _round_design(cells, protected, origin, cell_size, parameters, fixed_keys, loads, density, fdm_context, deadline):
    """Return verified rounded-solid metrics, exact surface and retained FDM core width."""
    radius, feature_bound = _round_radius(cells, origin, cell_size, fdm_context)
    nodes, moving, coordinates, tets = _round_grid(cells, protected, radius)
    world = origin + coordinates * cell_size
    local = world - world[:1]
    # Every tet lies inside its original cell. The refined face fans agree
    # across cells and each stays on its original side of the cell center.
    # Positive oriented volumes keep the radial boundary map one-to-one.
    volume = _round_tet_volume(local, tets, "Rounding produced a folded or degenerate tetrahedron.")
    _require(0 < volume < len(cells) * cell_size ** 3, "invalid-mesh",
             "The rounded solid did not remove a positive volume from the design cells.")
    if fdm_context is not None:
        rounded = world.astype(np.float32).astype(float)
        _round_tet_volume(rounded, tets, "Float32 capture folds or collapses a rounded tetrahedron.")
    mesh = MeshTet(np.ascontiguousarray(local.T), np.ascontiguousarray(tets.T))
    facets = mesh.boundary_facets()
    surface = _round_surface(mesh, facets, world, volume, deadline)
    cases = _round_elasticity(mesh, nodes, moving, facets, parameters, fixed_keys, loads)
    metrics = {"volumeMm3": volume, "massKg": volume * density * 1e-9,
               "maxVonMisesMpa": max(case["maxVonMisesMpa"] for case in cases),
               "maxDisplacementMm": max(case["maxDisplacementMm"] for case in cases),
               "safetyFactor": min(case["safetyFactor"] for case in cases), "cases": cases}
    return metrics, surface, feature_bound
